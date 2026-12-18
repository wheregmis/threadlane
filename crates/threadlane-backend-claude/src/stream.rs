//! Maps the lines of `claude -p --output-format stream-json --verbose` to
//! [`BackendEvent`]s (M1 §5 "Events"). Pure: no process, no I/O.

use serde_json::{Map, Value as Json};
use threadlane_core::backend::BackendEvent;
use threadlane_core::model::Urgency;
use threadlane_core::time::Timestamp;
use threadlane_mcp::SERVER_NAME;

mod cache;

use cache::StreamedCache;

/// Text in an error result that means the session to resume does not exist.
const NO_CONVERSATION: &str = "No conversation found";

/// How older Claude versions worded an exhausted subscription in the result
/// text, followed by `|<unix seconds>`.
const USAGE_LIMIT_TEXT: &str = "Claude AI usage limit reached";

/// The fields of a `result` line kept as the run's usage.
const USAGE_FIELDS: [&str; 4] = ["usage", "total_cost_usd", "num_turns", "modelUsage"];

/// Turns stdout lines into events, keeping what later lines depend on.
///
/// Produces at most one terminal event until [`Self::next_turn`]; every
/// line after it is ignored.
#[derive(Debug)]
pub(crate) struct StreamParser {
    expects_tools: bool,
    tool_prefix: String,
    seen_init: bool,
    ended: bool,
    ended_by_result: bool,
    /// Set by a `rate_limit_event` whose status says requests are refused.
    rate_limited: Option<Option<Timestamp>>,
    /// The `send_message` call whose input is streaming (#860).
    reply: Option<StreamedReply>,
    /// The cache counts this turn's partial messages reported (#902).
    cache: StreamedCache,
    /// The bare names of the system's tools this run is served (#993).
    system_tools: Vec<String>,
    /// Calls made by a system tool's bare name, by call id, until their
    /// result arrives (#993).
    bare_calls: Vec<(String, String)>,
    /// The system tools claude refused because they were called by their
    /// bare name, in the order first seen, since [`Self::take_misnamed`].
    misnamed: Vec<String>,
    /// Calls made by a system tool's full name, by call id, with its bare
    /// name, until their result arrives.
    prefixed_calls: Vec<(String, String)>,
    /// The system tools a full-name call succeeded for since
    /// [`Self::take_misnamed`], and not refused by a bare name after it: the
    /// agent recovered from a bare-name refusal on its own, so it needs no
    /// correction.
    recovered: Vec<String>,
}

/// A `send_message` call's input as it streams in.
#[derive(Debug)]
struct StreamedReply {
    /// The content block it is.
    index: Option<u64>,
    /// Its input JSON so far.
    input: String,
    /// The length of the text last reported.
    shown: usize,
    /// The urgency last reported, once its value is written.
    urgency: Option<Urgency>,
}

impl StreamParser {
    /// A parser for one process. `expects_tools` says whether the run was
    /// given the system's tools, so the `threadlane` server must connect.
    pub(crate) fn new(expects_tools: bool) -> Self {
        Self {
            expects_tools,
            tool_prefix: format!("mcp__{SERVER_NAME}__"),
            seen_init: false,
            ended: false,
            ended_by_result: false,
            rate_limited: None,
            reply: None,
            cache: StreamedCache::default(),
            system_tools: Vec::new(),
            bare_calls: Vec::new(),
            misnamed: Vec::new(),
            prefixed_calls: Vec::new(),
            recovered: Vec::new(),
        }
    }

    /// Names the system's tools served to this run, by their bare names, so
    /// a call that leaves out the server prefix can be told apart (#993).
    #[must_use]
    pub(crate) fn with_system_tools(mut self, names: Vec<String>) -> Self {
        self.system_tools = names;
        self
    }

    /// The system tools claude refused since the last call because the
    /// agent called them by their bare name, such as `github_cli` for
    /// `mcp__threadlane__github_cli`. Claude knows only the full name, so
    /// such a call always fails with "No such tool available", which reads
    /// as if the tool were withheld (#993). A tool the agent then called by
    /// its full name successfully is left out: it recovered on its own.
    pub(crate) fn take_misnamed(&mut self) -> Vec<String> {
        let recovered = std::mem::take(&mut self.recovered);
        let mut misnamed = std::mem::take(&mut self.misnamed);
        misnamed.retain(|name| !recovered.contains(name));
        misnamed
    }

    /// Whether the `system`/`init` line has been seen.
    pub(crate) fn seen_init(&self) -> bool {
        self.seen_init
    }

    /// Whether a terminal event has been produced.
    pub(crate) fn ended(&self) -> bool {
        self.ended
    }

    /// Whether the terminal event came from a `result` line, which ends a
    /// turn; the process may go on to another before it exits.
    pub(crate) fn ended_by_result(&self) -> bool {
        self.ended_by_result
    }

    /// Reads on after a `result` line, for a turn that follows it.
    pub(crate) fn next_turn(&mut self) {
        self.ended = false;
        self.ended_by_result = false;
        self.cache = StreamedCache::default();
    }

    /// The events one stdout line produces, in order.
    pub(crate) fn line(&mut self, line: &str) -> Vec<BackendEvent> {
        if self.ended {
            return Vec::new();
        }
        let line = line.trim();
        if line.is_empty() {
            return Vec::new();
        }
        let message: Json = match serde_json::from_str(line) {
            Ok(message) => message,
            Err(error) => {
                tracing::debug!(%error, "ignoring a stdout line that is not JSON");
                return Vec::new();
            }
        };
        let Some(message) = message.as_object() else {
            tracing::debug!("ignoring a stdout line that is not a JSON object");
            return Vec::new();
        };
        let events = match message.get("type").and_then(Json::as_str) {
            Some("system") => self.system(message),
            Some("assistant") => {
                self.note_bare_calls(message);
                self.assistant(message)
            }
            Some("user") => {
                let events = user(message);
                self.note_refusals(&events);
                events
            }
            Some("stream_event") => self.stream_event(message),
            Some("rate_limit_event") => {
                self.rate_limit(message);
                Vec::new()
            }
            Some("result") => {
                self.ended_by_result = true;
                let cache = std::mem::take(&mut self.cache);
                let mut event = self.result(message);
                if let BackendEvent::Finished {
                    usage: Json::Object(usage),
                    ..
                } = &mut event
                {
                    cache.fill(message, usage);
                }
                vec![event]
            }
            other => {
                tracing::debug!(kind = ?other, "ignoring a stream line of unknown type");
                Vec::new()
            }
        };
        if events.iter().any(BackendEvent::is_terminal) {
            self.ended = true;
        }
        events
    }

    fn system(&mut self, message: &Map<String, Json>) -> Vec<BackendEvent> {
        if message.get("subtype").and_then(Json::as_str) != Some("init") {
            return Vec::new();
        }
        let Some(session_id) = message.get("session_id").and_then(Json::as_str) else {
            tracing::debug!("ignoring an init line without a session id");
            return Vec::new();
        };
        self.seen_init = true;
        let mut events = vec![BackendEvent::SessionStarted {
            native_session_id: session_id.to_owned(),
        }];
        if self.expects_tools {
            let status = message
                .get("mcp_servers")
                .and_then(Json::as_array)
                .and_then(|servers| {
                    servers.iter().find(|server| {
                        server.get("name").and_then(Json::as_str) == Some(SERVER_NAME)
                    })
                })
                .map(|server| {
                    server
                        .get("status")
                        .and_then(Json::as_str)
                        .unwrap_or("unknown")
                });
            match status {
                Some("connected") => {}
                Some(status) => events.push(BackendEvent::Failed {
                    error: format!(
                        "the {SERVER_NAME} tool server did not connect (status {status})"
                    ),
                }),
                None => events.push(BackendEvent::Failed {
                    error: format!("claude did not load the {SERVER_NAME} tool server"),
                }),
            }
        }
        events
    }

    fn assistant(&self, message: &Map<String, Json>) -> Vec<BackendEvent> {
        content_blocks(message)
            .filter_map(|block| match block.get("type").and_then(Json::as_str) {
                Some("text") => Some(BackendEvent::Text {
                    text: block
                        .get("text")
                        .and_then(Json::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                }),
                // Only the fact of reasoning is kept, never its text.
                Some("thinking" | "redacted_thinking") => Some(BackendEvent::Thinking),
                Some("tool_use") => {
                    let name = block.get("name").and_then(Json::as_str).unwrap_or_default();
                    Some(BackendEvent::ToolUse {
                        call_id: block.get("id").and_then(Json::as_str).map(str::to_owned),
                        name: name
                            .strip_prefix(&self.tool_prefix)
                            .unwrap_or(name)
                            .to_owned(),
                        input: block.get("input").cloned().unwrap_or(Json::Null),
                    })
                }
                _ => None,
            })
            .collect()
    }

    /// Remembers the calls that name a system tool without the prefix, and
    /// those that name it in full. Claude is given every system tool
    /// prefixed, so a bare name came from the agent leaving the prefix out,
    /// and claude refuses it.
    fn note_bare_calls(&mut self, message: &Map<String, Json>) {
        if self.system_tools.is_empty() {
            return;
        }
        for block in content_blocks(message) {
            if block.get("type").and_then(Json::as_str) != Some("tool_use") {
                continue;
            }
            let (Some(id), Some(name)) = (
                block.get("id").and_then(Json::as_str),
                block.get("name").and_then(Json::as_str),
            ) else {
                continue;
            };
            if self.system_tools.iter().any(|tool| tool == name) {
                self.bare_calls.push((id.to_owned(), name.to_owned()));
            } else if let Some(bare) = name.strip_prefix(self.tool_prefix.as_str())
                && self.system_tools.iter().any(|tool| tool == bare)
            {
                self.prefixed_calls.push((id.to_owned(), bare.to_owned()));
            }
        }
    }

    /// Records each bare-name call whose result was an error: claude refused
    /// it. A full-name call that succeeded marks its tool recovered.
    fn note_refusals(&mut self, events: &[BackendEvent]) {
        for event in events {
            let BackendEvent::ToolResult {
                call_id: Some(id),
                is_error,
                ..
            } = event
            else {
                continue;
            };
            if let Some(at) = self.prefixed_calls.iter().position(|(call, _)| call == id) {
                let (_, name) = self.prefixed_calls.swap_remove(at);
                if !*is_error && !self.recovered.contains(&name) {
                    self.recovered.push(name);
                }
                continue;
            }
            let Some(at) = self.bare_calls.iter().position(|(call, _)| call == id) else {
                continue;
            };
            let (_, name) = self.bare_calls.swap_remove(at);
            if *is_error {
                // The last outcome for a tool wins: a refusal after a
                // recovery needs a correction again.
                self.recovered.retain(|tool| *tool != name);
                if !self.misnamed.contains(&name) {
                    self.misnamed.push(name);
                }
            }
        }
    }

    fn rate_limit(&mut self, message: &Map<String, Json>) {
        let info = message.get("rate_limit_info");
        let status = info
            .and_then(|info| info.get("status"))
            .and_then(Json::as_str);
        // `allowed_warning` means close to the limit, not over it.
        if matches!(status, Some("allowed" | "allowed_warning")) {
            self.rate_limited = None;
            return;
        }
        let resets_at = info
            .and_then(|info| info.get("resetsAt"))
            .and_then(unix_seconds);
        tracing::debug!(?status, "claude reported a rate limit");
        self.rate_limited = Some(resets_at);
    }

    pub(crate) fn result(&self, message: &Map<String, Json>) -> BackendEvent {
        let subtype = message
            .get("subtype")
            .and_then(Json::as_str)
            .unwrap_or_default();
        let is_error = message
            .get("is_error")
            .and_then(Json::as_bool)
            .unwrap_or(false)
            || subtype != "success";
        let result_text = message.get("result").and_then(Json::as_str);
        if !is_error {
            let usage: Map<String, Json> = USAGE_FIELDS
                .iter()
                .filter_map(|field| {
                    message
                        .get(*field)
                        .map(|value| ((*field).to_owned(), value.clone()))
                })
                .collect();
            return BackendEvent::Finished {
                final_text: result_text.map(str::to_owned),
                usage: Json::Object(usage),
            };
        }
        let mut errors: Vec<&str> = message
            .get("errors")
            .and_then(Json::as_array)
            .map(|errors| errors.iter().filter_map(Json::as_str).collect())
            .unwrap_or_default();
        if let Some(text) = result_text {
            errors.push(text);
        }
        if errors.iter().any(|error| error.contains(NO_CONVERSATION)) {
            return BackendEvent::SessionMissing;
        }
        if let Some(resets_at) = self.rate_limited {
            return BackendEvent::UsageLimit { resets_at };
        }
        if message.get("api_error_status").and_then(Json::as_i64) == Some(429) {
            return BackendEvent::UsageLimit { resets_at: None };
        }
        if let Some(rest) = result_text.and_then(|text| text.strip_prefix(USAGE_LIMIT_TEXT)) {
            let resets_at = rest
                .strip_prefix('|')
                .and_then(|seconds| seconds.trim().parse::<i64>().ok())
                .and_then(|seconds| seconds.checked_mul(1000))
                .map(Timestamp::from_millis);
            return BackendEvent::UsageLimit { resets_at };
        }
        let error = if errors.is_empty() {
            format!("claude ended with {subtype}")
        } else {
            errors.join("; ")
        };
        BackendEvent::Failed { error }
    }
}

impl StreamParser {
    /// A partial-message line, printed with `--include-partial-messages`:
    /// a text block's delta is kept, as [`BackendEvent::TextDelta`], and
    /// the text of a `send_message` call as it is written, as
    /// [`BackendEvent::ReplyDraft`]. Other tool input and thinking deltas
    /// are dropped; their blocks arrive whole later. Message usage is kept
    /// for the turn's result, in [`StreamedCache`].
    fn stream_event(&mut self, message: &Map<String, Json>) -> Vec<BackendEvent> {
        let Some(event) = message.get("event") else {
            return Vec::new();
        };
        self.cache.event(message, event);
        let index = event["index"].as_u64();
        let delta = &event["delta"];
        match event["type"].as_str() {
            Some("content_block_start") => {
                let block = &event["content_block"];
                self.reply = (block["type"] == "tool_use"
                    && block["name"]
                        .as_str()
                        .and_then(|name| name.strip_prefix(&self.tool_prefix))
                        == Some(SEND_MESSAGE))
                .then(|| StreamedReply {
                    index,
                    input: String::new(),
                    shown: 0,
                    urgency: None,
                });
                Vec::new()
            }
            Some("content_block_delta") if delta["type"] == "text_delta" => delta["text"]
                .as_str()
                .filter(|text| !text.is_empty())
                .map(|text| BackendEvent::TextDelta {
                    text: text.to_owned(),
                })
                .into_iter()
                .collect(),
            Some("content_block_delta") if delta["type"] == "input_json_delta" => {
                let Some(reply) = self.reply.as_mut().filter(|reply| reply.index == index) else {
                    return Vec::new();
                };
                reply
                    .input
                    .push_str(delta["partial_json"].as_str().unwrap_or_default());
                let urgency = partial_member(&reply.input, "urgency")
                    .filter(|(_, complete)| *complete)
                    .and_then(|(value, _)| value.parse::<Urgency>().ok());
                match partial_text(&reply.input) {
                    Some(text) if text.len() > reply.shown || urgency != reply.urgency => {
                        reply.shown = text.len();
                        reply.urgency = urgency;
                        vec![BackendEvent::ReplyDraft { text, urgency }]
                    }
                    _ => Vec::new(),
                }
            }
            Some("content_block_stop" | "message_start") => {
                if self
                    .reply
                    .as_ref()
                    .is_some_and(|reply| reply.index == index)
                    || event["type"] == "message_start"
                {
                    self.reply = None;
                }
                Vec::new()
            }
            _ => Vec::new(),
        }
    }
}

/// The system tool whose text is the lead's reply.
const SEND_MESSAGE: &str = "send_message";

/// The `text` member of a JSON object still being written, decoded as far
/// as it goes, or `None` before its value starts.
fn partial_text(json: &str) -> Option<String> {
    partial_member(json, "text").map(|(text, _)| text)
}

/// The string member `key` of a JSON object still being written, decoded
/// as far as it goes, and whether it closed; `None` before its value
/// starts or when the value is not a string.
fn partial_member(json: &str, key: &str) -> Option<(String, bool)> {
    let mut chars = json.chars().peekable();
    let mut depth = 0_u32;
    let mut expect_key = false;
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                depth += 1;
                expect_key = depth == 1;
            }
            '[' => depth += 1,
            '}' | ']' => depth = depth.saturating_sub(1),
            ',' if depth == 1 => expect_key = true,
            '"' => {
                let (string, complete) = partial_string(&mut chars);
                if !(depth == 1 && expect_key) {
                    continue;
                }
                expect_key = false;
                if !complete || string != key {
                    continue;
                }
                while chars.next_if(|c| c.is_whitespace()).is_some() {}
                chars.next_if_eq(&':')?;
                while chars.next_if(|c| c.is_whitespace()).is_some() {}
                chars.next_if_eq(&'"')?;
                return Some(partial_string(&mut chars));
            }
            _ => {}
        }
    }
    None
}

/// A JSON string after its opening quote, decoded up to its closing quote
/// or as far as it is written, and whether it closed. A escape cut off at
/// the end is left out.
fn partial_string(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> (String, bool) {
    let mut out = String::new();
    while let Some(c) = chars.next() {
        match c {
            '"' => return (out, true),
            '\\' => {
                let Some(escaped) = chars.next() else {
                    return (out, false);
                };
                match escaped {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    'b' => out.push('\u{8}'),
                    'f' => out.push('\u{c}'),
                    'u' => {
                        let Some(unit) = hex4(chars) else {
                            return (out, false);
                        };
                        if (0xD800..0xDC00).contains(&unit) {
                            // A surrogate pair: the low half must follow.
                            if chars.next() != Some('\\') || chars.next() != Some('u') {
                                return (out, false);
                            }
                            let Some(low) = hex4(chars) else {
                                return (out, false);
                            };
                            let code = 0x10000
                                + ((unit - 0xD800) << 10)
                                + (low.wrapping_sub(0xDC00) & 0x3FF);
                            out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                        } else {
                            out.push(char::from_u32(unit).unwrap_or('\u{fffd}'));
                        }
                    }
                    other => out.push(other),
                }
            }
            c => out.push(c),
        }
    }
    (out, false)
}

/// Four hex digits, or `None` when they are cut off.
fn hex4(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<u32> {
    let mut unit = 0;
    for _ in 0..4 {
        unit = unit * 16 + chars.next()?.to_digit(16)?;
    }
    Some(unit)
}

fn user(message: &Map<String, Json>) -> Vec<BackendEvent> {
    content_blocks(message)
        .filter(|block| block.get("type").and_then(Json::as_str) == Some("tool_result"))
        .map(|block| BackendEvent::ToolResult {
            call_id: block
                .get("tool_use_id")
                .and_then(Json::as_str)
                .map(str::to_owned),
            output: block.get("content").cloned().unwrap_or(Json::Null),
            is_error: block
                .get("is_error")
                .and_then(Json::as_bool)
                .unwrap_or(false),
        })
        .collect()
}

fn content_blocks(message: &Map<String, Json>) -> impl Iterator<Item = &Map<String, Json>> {
    message
        .get("message")
        .and_then(|inner| inner.get("content"))
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
        .filter_map(Json::as_object)
}

fn unix_seconds(value: &Json) -> Option<Timestamp> {
    let millis = match value.as_i64() {
        Some(seconds) => seconds.checked_mul(1000)?,
        // Observed as an integer; a float is accepted in case that changes.
        // `as` saturates, which is fine for a reset time.
        None => (value.as_f64().filter(|seconds| seconds.is_finite())? * 1000.0).round() as i64,
    };
    Some(Timestamp::from_millis(millis))
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::json;

    const SESSION: &str = "0b9d4c6e-3f0a-4a7e-9a52-6f1e7f9e2c11";

    fn init(status: &str) -> String {
        json!({
            "type": "system", "subtype": "init", "cwd": "/tmp/x", "session_id": SESSION,
            "tools": ["mcp__threadlane__send_message"],
            "mcp_servers": [{"name": "threadlane", "status": status}],
            "model": "claude-haiku-4-5", "permissionMode": "bypassPermissions",
        })
        .to_string()
    }

    fn feed(parser: &mut StreamParser, lines: &[&str]) -> Vec<BackendEvent> {
        lines.iter().flat_map(|line| parser.line(line)).collect()
    }

    /// #993: run 635d4717 on 2026-12-17 called `memory_view` and
    /// `github_cli` bare; claude refused both, and the agent ended the sweep
    /// thinking they were withheld.
    #[test]
    fn bare_system_tool_calls_that_claude_refuses_are_reported_once() {
        let mut parser = StreamParser::new(true).with_system_tools(vec![
            "github_cli".to_owned(),
            "memory_view".to_owned(),
            "list_tasks".to_owned(),
        ]);
        let calls = json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "id": "toolu_1", "name": "memory_view", "input": {}},
            {"type": "tool_use", "id": "toolu_2", "name": "github_cli", "input": {}},
            {"type": "tool_use", "id": "toolu_3", "name": "github_cli", "input": {}},
            {"type": "tool_use", "id": "toolu_4", "name": "mcp__threadlane__list_tasks", "input": {}},
            {"type": "tool_use", "id": "toolu_5", "name": "Bash", "input": {}},
        ]}})
        .to_string();
        let refused = |id: &str, name: &str| {
            json!({"type": "user", "message": {"content": [{
                "type": "tool_result", "tool_use_id": id, "is_error": true,
                "content": format!("<tool_use_error>Error: No such tool available: {name}</tool_use_error>"),
            }]}})
            .to_string()
        };
        let failed = |id: &str| {
            json!({"type": "user", "message": {"content": [{
                "type": "tool_result", "tool_use_id": id, "is_error": true, "content": "boom",
            }]}})
            .to_string()
        };
        let events = feed(
            &mut parser,
            &[
                &calls,
                &refused("toolu_1", "memory_view"),
                &refused("toolu_2", "github_cli"),
                &refused("toolu_3", "github_cli"),
                &failed("toolu_4"),
                &failed("toolu_5"),
            ],
        );
        assert_eq!(
            events.len(),
            10,
            "the stream itself is unchanged: {events:?}"
        );
        assert_eq!(parser.take_misnamed(), ["memory_view", "github_cli"]);
        assert!(
            parser.take_misnamed().is_empty(),
            "each refusal is reported once"
        );
    }

    /// Review of #994: in most lane-2 turns with a refused bare call the
    /// agent retried by the full name and it worked; such a tool needs no
    /// correction, while one whose full-name call failed too still does.
    #[test]
    fn a_bare_call_recovered_by_a_successful_full_name_call_is_not_reported() {
        let mut parser = StreamParser::new(true)
            .with_system_tools(vec!["github_cli".to_owned(), "memory_view".to_owned()]);
        let call = |id: &str, name: &str| {
            json!({"type": "assistant", "message": {"content": [
                {"type": "tool_use", "id": id, "name": name, "input": {}},
            ]}})
            .to_string()
        };
        let result = |id: &str, is_error: bool| {
            json!({"type": "user", "message": {"content": [{
                "type": "tool_result", "tool_use_id": id, "is_error": is_error, "content": "x",
            }]}})
            .to_string()
        };
        feed(
            &mut parser,
            &[
                &call("toolu_1", "github_cli"),
                &result("toolu_1", true),
                &call("toolu_2", "mcp__threadlane__github_cli"),
                &result("toolu_2", false),
                &call("toolu_3", "memory_view"),
                &result("toolu_3", true),
                &call("toolu_4", "mcp__threadlane__memory_view"),
                &result("toolu_4", true),
            ],
        );
        assert_eq!(parser.take_misnamed(), ["memory_view"]);
        feed(
            &mut parser,
            &[&call("toolu_5", "github_cli"), &result("toolu_5", true)],
        );
        assert_eq!(
            parser.take_misnamed(),
            ["github_cli"],
            "a recovery counts for its own turn only"
        );
    }

    /// Review of #994: the last outcome for a tool wins. A bare call refused
    /// after a successful full-name call needs a correction again, and a
    /// full-name call that succeeds after that suppresses it once more.
    #[test]
    fn a_refusal_after_a_recovery_is_reported() {
        let mut parser = StreamParser::new(true)
            .with_system_tools(vec!["github_cli".to_owned(), "memory_view".to_owned()]);
        let call = |id: &str, name: &str| {
            json!({"type": "assistant", "message": {"content": [
                {"type": "tool_use", "id": id, "name": name, "input": {}},
            ]}})
            .to_string()
        };
        let result = |id: &str, is_error: bool| {
            json!({"type": "user", "message": {"content": [{
                "type": "tool_result", "tool_use_id": id, "is_error": is_error, "content": "x",
            }]}})
            .to_string()
        };
        feed(
            &mut parser,
            &[
                &call("toolu_1", "github_cli"),
                &result("toolu_1", true),
                &call("toolu_2", "mcp__threadlane__github_cli"),
                &result("toolu_2", false),
                &call("toolu_3", "github_cli"),
                &result("toolu_3", true),
            ],
        );
        assert_eq!(parser.take_misnamed(), ["github_cli"]);
        feed(
            &mut parser,
            &[
                &call("toolu_4", "mcp__threadlane__memory_view"),
                &result("toolu_4", false),
                &call("toolu_5", "memory_view"),
                &result("toolu_5", true),
                &call("toolu_6", "mcp__threadlane__memory_view"),
                &result("toolu_6", false),
            ],
        );
        assert!(
            parser.take_misnamed().is_empty(),
            "a full-name success after the refusal still recovers"
        );
    }

    #[test]
    fn bare_names_are_not_watched_without_system_tools() {
        let mut parser = StreamParser::new(false);
        feed(
            &mut parser,
            &[
                &json!({"type": "assistant", "message": {"content": [
                    {"type": "tool_use", "id": "toolu_1", "name": "github_cli", "input": {}},
                ]}})
                .to_string(),
                &json!({"type": "user", "message": {"content": [{
                    "type": "tool_result", "tool_use_id": "toolu_1", "is_error": true, "content": "x",
                }]}})
                .to_string(),
            ],
        );
        assert!(parser.take_misnamed().is_empty());
    }

    #[test]
    fn init_reports_the_session() {
        let mut parser = StreamParser::new(true);
        assert_eq!(
            parser.line(&init("connected")),
            vec![BackendEvent::SessionStarted {
                native_session_id: SESSION.to_owned()
            }]
        );
        assert!(parser.seen_init());
        assert!(!parser.ended());
    }

    #[test]
    fn init_without_a_connected_tool_server_fails_when_tools_were_given() {
        let mut parser = StreamParser::new(true);
        let events = parser.line(&init("failed"));
        assert_eq!(events.len(), 2);
        assert!(matches!(&events[1], BackendEvent::Failed { error } if error.contains("failed")));
        assert!(parser.ended());
        assert!(!parser.ended_by_result());

        let mut missing = StreamParser::new(true);
        let line =
            json!({"type": "system", "subtype": "init", "session_id": SESSION, "mcp_servers": []})
                .to_string();
        assert!(matches!(
            missing.line(&line).last(),
            Some(BackendEvent::Failed { .. })
        ));

        let mut no_tools = StreamParser::new(false);
        assert_eq!(no_tools.line(&init("failed")).len(), 1);
    }

    #[test]
    fn other_system_lines_are_ignored() {
        let mut parser = StreamParser::new(false);
        let hook =
            json!({"type": "system", "subtype": "hook_started", "session_id": SESSION}).to_string();
        let response =
            json!({"type": "system", "subtype": "hook_response", "output": "x"}).to_string();
        assert!(feed(&mut parser, &[&hook, &response]).is_empty());
        assert!(!parser.seen_init());
    }

    #[test]
    fn assistant_text_and_tool_use() {
        let mut parser = StreamParser::new(true);
        let text = json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "On it."}]}, "session_id": SESSION}).to_string();
        let tool = json!({"type": "assistant", "message": {"content": [
            {"type": "thinking", "thinking": "…"},
            {"type": "tool_use", "id": "toolu_01X", "name": "mcp__threadlane__send_message", "input": {"text": "hello"}},
            {"type": "tool_use", "id": "toolu_02Y", "name": "Bash", "input": {"command": "ls"}},
        ]}}).to_string();
        assert_eq!(
            feed(&mut parser, &[&text, &tool]),
            vec![
                BackendEvent::Text {
                    text: "On it.".to_owned()
                },
                BackendEvent::Thinking,
                BackendEvent::ToolUse {
                    call_id: Some("toolu_01X".to_owned()),
                    name: "send_message".to_owned(),
                    input: json!({"text": "hello"}),
                },
                BackendEvent::ToolUse {
                    call_id: Some("toolu_02Y".to_owned()),
                    name: "Bash".to_owned(),
                    input: json!({"command": "ls"}),
                },
            ]
        );
    }

    #[test]
    fn partial_text_is_read_as_deltas_and_other_deltas_are_dropped() {
        // As printed by `claude -p --include-partial-messages`.
        let mut parser = StreamParser::new(false);
        let line = |event: Json| {
            json!({"type": "stream_event", "event": event, "session_id": SESSION}).to_string()
        };
        let lines = [
            line(json!({"type": "message_start", "message": {"id": "msg_01"}})),
            line(json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}})),
            line(json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "Hel"}})),
            line(json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": ""}})),
            line(json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "lo."}})),
            line(json!({"type": "content_block_delta", "index": 1, "delta": {"type": "input_json_delta", "partial_json": "{\"te"}})),
            line(json!({"type": "content_block_delta", "index": 2, "delta": {"type": "thinking_delta", "thinking": "secret"}})),
            line(json!({"type": "content_block_stop", "index": 0})),
            json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "Hello."}]}}).to_string(),
        ];
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        assert_eq!(
            feed(&mut parser, &lines),
            vec![
                BackendEvent::TextDelta {
                    text: "Hel".to_owned()
                },
                BackendEvent::TextDelta {
                    text: "lo.".to_owned()
                },
                BackendEvent::Text {
                    text: "Hello.".to_owned()
                },
            ]
        );
    }

    #[test]
    fn thinking_blocks_are_a_signal_without_their_text() {
        // Recorded from claude 2.x with `--effort high`: each block comes on
        // its own line, and the thinking text is empty with a signature.
        let mut parser = StreamParser::new(false);
        let thinking = json!({"type": "assistant", "message": {"id": "msg_01", "role": "assistant", "content": [
            {"type": "thinking", "thinking": "", "signature": "CAQS4wYKEAgUGAI4AUIIdGhpbmtpbm"},
        ]}, "session_id": SESSION}).to_string();
        let redacted = json!({"type": "assistant", "message": {"content": [
            {"type": "redacted_thinking", "data": "EmwKAhgBEgy3va3pzix"},
        ]}})
        .to_string();
        let worded = json!({"type": "assistant", "message": {"content": [
            {"type": "thinking", "thinking": "The user's secret plan is", "signature": "x"},
        ]}})
        .to_string();
        let text = json!({"type": "assistant", "message": {"id": "msg_01", "content": [
            {"type": "text", "text": "9.9 is larger."},
        ]}})
        .to_string();
        let events = feed(&mut parser, &[&thinking, &redacted, &worded, &text]);
        assert_eq!(
            events,
            vec![
                BackendEvent::Thinking,
                BackendEvent::Thinking,
                BackendEvent::Thinking,
                BackendEvent::Text {
                    text: "9.9 is larger.".to_owned()
                },
            ]
        );
        let journaled = serde_json::to_string(&events).unwrap();
        assert!(!journaled.contains("secret"), "{journaled}");
        assert!(!journaled.contains("signature"), "{journaled}");
        assert!(!parser.ended());
    }

    #[test]
    fn user_tool_results() {
        let mut parser = StreamParser::new(true);
        let line = json!({"type": "user", "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "toolu_01X", "content": [{"type": "text", "text": "{\"sent\":true}"}]},
            {"type": "tool_result", "tool_use_id": "toolu_02Y", "content": "boom", "is_error": true},
            {"type": "text", "text": "ignored"},
        ]}}).to_string();
        assert_eq!(
            parser.line(&line),
            vec![
                BackendEvent::ToolResult {
                    call_id: Some("toolu_01X".to_owned()),
                    output: json!([{"type": "text", "text": "{\"sent\":true}"}]),
                    is_error: false,
                },
                BackendEvent::ToolResult {
                    call_id: Some("toolu_02Y".to_owned()),
                    output: json!("boom"),
                    is_error: true,
                },
            ]
        );
    }

    fn success() -> String {
        json!({
            "type": "result", "subtype": "success", "is_error": false, "result": "Done.",
            "session_id": SESSION, "num_turns": 2, "total_cost_usd": 0.0123,
            "usage": {"input_tokens": 10, "output_tokens": 5}, "modelUsage": {"claude-haiku-4-5": {}},
            "api_error_status": null, "duration_ms": 1234,
        })
        .to_string()
    }

    fn error_result(errors: &[&str], api_error_status: Option<i64>) -> String {
        json!({
            "type": "result", "subtype": "error_during_execution", "is_error": true,
            "errors": errors, "api_error_status": api_error_status, "session_id": SESSION,
        })
        .to_string()
    }

    #[test]
    fn result_success_finishes_with_usage() {
        let mut parser = StreamParser::new(false);
        assert_eq!(
            parser.line(&success()),
            vec![BackendEvent::Finished {
                final_text: Some("Done.".to_owned()),
                usage: json!({
                    "usage": {"input_tokens": 10, "output_tokens": 5},
                    "total_cost_usd": 0.0123,
                    "num_turns": 2,
                    "modelUsage": {"claude-haiku-4-5": {}},
                }),
            }]
        );
        assert!(parser.ended());
        assert!(parser.ended_by_result());
        assert!(
            parser.line(&success()).is_empty(),
            "one terminal event only"
        );
    }

    #[test]
    fn allowed_rate_limit_events_change_nothing() {
        let mut parser = StreamParser::new(false);
        let allowed = json!({"type": "rate_limit_event", "rate_limit_info": {"status": "allowed", "resetsAt": 1_794_892_800, "rateLimitType": "five_hour"}}).to_string();
        assert!(parser.line(&allowed).is_empty());
        assert!(matches!(
            parser.line(&error_result(&["boom"], None)).as_slice(),
            [BackendEvent::Failed { error }] if error == "boom"
        ));
    }

    #[test]
    fn a_rejected_rate_limit_turns_an_error_into_a_usage_limit() {
        let mut parser = StreamParser::new(false);
        let rejected = json!({"type": "rate_limit_event", "rate_limit_info": {"status": "rejected", "resetsAt": 1_794_892_800}}).to_string();
        assert!(parser.line(&rejected).is_empty());
        assert_eq!(
            parser.line(&error_result(&["limit"], None)),
            vec![BackendEvent::UsageLimit {
                resets_at: Some(Timestamp::from_millis(1_794_892_800_000))
            }]
        );
    }

    #[test]
    fn status_429_is_a_usage_limit() {
        let mut parser = StreamParser::new(false);
        assert_eq!(
            parser.line(&error_result(&["API Error: 429"], Some(429))),
            vec![BackendEvent::UsageLimit { resets_at: None }]
        );
    }

    #[test]
    fn no_conversation_found_is_session_missing() {
        let mut parser = StreamParser::new(false);
        let line = error_result(
            &[&format!("No conversation found with session ID: {SESSION}")],
            None,
        );
        assert_eq!(parser.line(&line), vec![BackendEvent::SessionMissing]);
        assert!(parser.ended_by_result());
    }

    #[test]
    fn other_errors_fail_with_their_text() {
        let mut parser = StreamParser::new(false);
        let line = json!({"type": "result", "subtype": "error_max_turns", "is_error": false, "session_id": SESSION}).to_string();
        assert_eq!(
            parser.line(&line),
            vec![BackendEvent::Failed {
                error: "claude ended with error_max_turns".to_owned()
            }]
        );

        let mut text = StreamParser::new(false);
        let line = json!({"type": "result", "subtype": "success", "is_error": true, "result": "API Error: 500 overloaded"}).to_string();
        assert_eq!(
            text.line(&line),
            vec![BackendEvent::Failed {
                error: "API Error: 500 overloaded".to_owned()
            }]
        );
    }

    #[test]
    fn garbage_lines_are_ignored() {
        let mut parser = StreamParser::new(false);
        let lines = [
            "",
            "   ",
            "not json",
            "{\"type\": ",
            "[1, 2, 3]",
            "42",
            r#"{"type":"stream_event","event":{}}"#,
            r#"{"no_type":true}"#,
            r#"{"type":"assistant"}"#,
            r#"{"type":"user","message":{"content":"plain text"}}"#,
        ];
        assert!(feed(&mut parser, &lines).is_empty());
        assert!(!parser.ended());
    }

    #[test]
    fn the_text_of_a_send_message_call_streams_as_it_is_written() {
        let mut parser = StreamParser::new(true);
        let line = |event: Json| {
            json!({"type": "stream_event", "event": event, "session_id": SESSION}).to_string()
        };
        let input = |index: u64, partial: &str| {
            line(json!({"type": "content_block_delta", "index": index,
                "delta": {"type": "input_json_delta", "partial_json": partial}}))
        };
        let lines = [
            line(json!({"type": "message_start", "message": {"id": "msg_01"}})),
            // Another tool's input is not a reply.
            line(
                json!({"type": "content_block_start", "index": 0, "content_block":
                {"type": "tool_use", "id": "toolu_0", "name": "mcp__threadlane__create_task", "input": {}}}),
            ),
            input(0, r#"{"text": "not this"}"#),
            line(json!({"type": "content_block_stop", "index": 0})),
            line(
                json!({"type": "content_block_start", "index": 1, "content_block":
                {"type": "tool_use", "id": "toolu_1", "name": "mcp__threadlane__send_message", "input": {}}}),
            ),
            input(1, r#"{"urgency":"normal","te"#),
            input(1, r#"xt": "Line one\n"#),
            input(1, r#"\"two\" \ud83d"#),
            input(1, r#"\ude00 caf\u00"#),
            input(1, r#"e9"}"#),
            line(json!({"type": "content_block_stop", "index": 1})),
            input(1, r#"late"#),
        ];
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        let drafts: Vec<String> = feed(&mut parser, &lines)
            .into_iter()
            .map(|event| match event {
                BackendEvent::ReplyDraft {
                    text,
                    urgency: Some(Urgency::Normal),
                } => text,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            drafts,
            [
                "Line one\n",
                "Line one\n\"two\" ",
                "Line one\n\"two\" \u{1f600} caf",
                "Line one\n\"two\" \u{1f600} café",
            ]
        );
    }

    #[test]
    fn a_reply_urgency_is_unknown_until_its_value_is_written() {
        let mut parser = StreamParser::new(true);
        let line = |event: Json| {
            json!({"type": "stream_event", "event": event, "session_id": SESSION}).to_string()
        };
        let input = |partial: &str| {
            line(json!({"type": "content_block_delta", "index": 0,
                "delta": {"type": "input_json_delta", "partial_json": partial}}))
        };
        let lines = [
            line(
                json!({"type": "content_block_start", "index": 0, "content_block":
                {"type": "tool_use", "id": "toolu_1", "name": "mcp__threadlane__send_message", "input": {}}}),
            ),
            input(r#"{"text": "Later"#),
            input(r#"", "urgency": "lo"#),
            input(r#"w"}"#),
        ];
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        assert_eq!(
            feed(&mut parser, &lines),
            [
                BackendEvent::ReplyDraft {
                    text: "Later".to_owned(),
                    urgency: None,
                },
                BackendEvent::ReplyDraft {
                    text: "Later".to_owned(),
                    urgency: Some(Urgency::Low),
                },
            ]
        );
    }

    #[test]
    fn a_partial_text_member_decodes_as_far_as_it_is_written() {
        assert_eq!(partial_text(r#"{"te"#), None);
        assert_eq!(partial_text(r#"{"text""#), None);
        assert_eq!(partial_text(r#"{"text": "#), None);
        assert_eq!(partial_text(r#"{"text": ""#).as_deref(), Some(""));
        assert_eq!(partial_text(r#"{"text": "a\"#).as_deref(), Some("a"));
        // A nested or later member named text is not the one.
        assert_eq!(
            partial_text(r#"{"meta": {"text": "no"}, "note": "text", "text": "yes"#).as_deref(),
            Some("yes")
        );
    }
}
