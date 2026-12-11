//! Cache counts read from partial-message events, kept to fill a final
//! `result` that omits them (#902).
//!
//! With `--include-partial-messages`, each API message of a turn streams a
//! `message_start` (its `message.usage`) and `message_delta`s (their
//! `usage`), whose counts are running totals for that message, then a
//! `message_stop`. The turn's `result` reports the turn's usage, summed over
//! its messages. When that report leaves out a cache count, the sum of each
//! message's latest explicit count stands in, but only when every message
//! of the turn reported that count and the events plainly belong to the
//! turn. Anything else leaves the count out: unknown, never zero.

use serde_json::{Map, Value as Json};

/// The cache counts a turn's usage may carry.
const FIELDS: [&str; 2] = ["cache_read_input_tokens", "cache_creation_input_tokens"];

/// The cache counts the partial-message events of one turn reported.
#[derive(Debug, Default)]
pub(super) struct StreamedCache {
    /// The turn's messages, in order.
    messages: Vec<Message>,
    /// The session the events named.
    session: Option<String>,
    /// Set when the events can't be matched to the turn's result.
    ambiguous: bool,
}

#[derive(Debug)]
struct Message {
    id: String,
    /// The latest count of each of [`FIELDS`] the message reported.
    counts: [Option<u64>; 2],
    stopped: bool,
}

impl StreamedCache {
    /// Reads a `stream_event` line's usage.
    pub(super) fn event(&mut self, message: &Map<String, Json>, event: &Json) {
        let kind = event["type"].as_str();
        if !matches!(
            kind,
            Some("message_start" | "message_delta" | "message_stop")
        ) {
            return;
        }
        // A subagent's messages may or may not be in the turn's result.
        if message
            .get("parent_tool_use_id")
            .is_some_and(|parent| !parent.is_null())
        {
            self.ambiguous = true;
            return;
        }
        match message.get("session_id").and_then(Json::as_str) {
            Some(session) if self.session.as_deref().is_some_and(|seen| seen != session) => {
                self.ambiguous = true;
                return;
            }
            Some(session) => self.session = Some(session.to_owned()),
            None => {}
        }
        match kind {
            Some("message_start") => {
                let Some(id) = event["message"]["id"].as_str() else {
                    self.ambiguous = true;
                    return;
                };
                // A repeated start of the same message is not a new one.
                if self.messages.last().is_none_or(|last| last.id != id) {
                    if self.messages.iter().any(|seen| seen.id == id) {
                        self.ambiguous = true;
                        return;
                    }
                    self.messages.push(Message {
                        id: id.to_owned(),
                        counts: [None; 2],
                        stopped: false,
                    });
                }
                self.counts(&event["message"]["usage"]);
            }
            Some("message_delta") => self.counts(&event["usage"]),
            _ => match self.messages.last_mut() {
                Some(last) => last.stopped = true,
                None => self.ambiguous = true,
            },
        }
    }

    /// Takes the current message's latest counts from `usage`.
    fn counts(&mut self, usage: &Json) {
        let Some(message) = self.messages.last_mut().filter(|last| !last.stopped) else {
            self.ambiguous = true;
            return;
        };
        for (field, count) in FIELDS.iter().zip(message.counts.iter_mut()) {
            match usage.get(*field) {
                None | Some(Json::Null) => {}
                // Running totals for the message: the latest replaces the
                // last, and one that falls means the events don't add up.
                Some(value) => match value.as_u64() {
                    Some(value) if count.is_none_or(|last| last <= value) => *count = Some(value),
                    _ => self.ambiguous = true,
                },
            }
        }
    }

    /// Fills the cache counts the turn's `result` line leaves out of
    /// `usage`, its kept usage, when the events can be matched to it.
    pub(super) fn fill(self, result: &Map<String, Json>, usage: &mut Map<String, Json>) {
        if self.ambiguous || self.messages.is_empty() {
            return;
        }
        if self.messages.iter().any(|message| !message.stopped) {
            return;
        }
        // Only a result naming the session the events named is their turn's.
        let result_session = result.get("session_id").and_then(Json::as_str);
        if result_session.is_none() || result_session != self.session.as_deref() {
            return;
        }
        let Some(Json::Object(counts)) = usage.get_mut("usage") else {
            return;
        };
        for (index, field) in FIELDS.iter().enumerate() {
            if counts.contains_key(*field) {
                continue;
            }
            let total = self.messages.iter().try_fold(0u64, |total, message| {
                total.checked_add(message.counts[index]?)
            });
            if let Some(total) = total {
                counts.insert((*field).to_owned(), total.into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    //! Offline stand-ins for `claude -p --output-format stream-json --verbose
    //! --include-partial-messages`: no capture of a backend that leaves cache
    //! counts out of its result was available, so the lines are shaped after
    //! the Messages API's streaming events and Claude Code's `result` line.

    use serde_json::json;
    use threadlane_core::backend::BackendEvent;

    use super::super::StreamParser;
    use super::*;

    const SESSION: &str = "0b4e1c7a-2c3e-4bb4-9a43-9d7c5a1f0001";

    fn event(event: Json) -> String {
        json!({"type": "stream_event", "event": event, "session_id": SESSION,
            "parent_tool_use_id": null})
        .to_string()
    }

    fn start(id: &str, usage: Json) -> String {
        event(json!({"type": "message_start", "message": {"id": id, "usage": usage}}))
    }

    fn delta(usage: Json) -> String {
        event(
            json!({"type": "message_delta", "delta": {"stop_reason": "end_turn"}, "usage": usage}),
        )
    }

    fn stop() -> String {
        event(json!({"type": "message_stop"}))
    }

    fn result(usage: Json) -> String {
        json!({"type": "result", "subtype": "success", "is_error": false, "result": "Done.",
            "session_id": SESSION, "num_turns": 1, "total_cost_usd": 0.01, "usage": usage})
        .to_string()
    }

    /// The `usage` member of the turn's finished event.
    fn usage_after(parser: &mut StreamParser, lines: &[String]) -> Json {
        let events: Vec<BackendEvent> = lines.iter().flat_map(|line| parser.line(line)).collect();
        let Some(BackendEvent::Finished { usage, .. }) = events.last() else {
            panic!("no finished event: {events:?}");
        };
        if parser.ended_by_result() {
            parser.next_turn();
        }
        usage["usage"].clone()
    }

    /// A turn of two messages whose cache counts arrive only in their late
    /// `message_delta`s, one repeated, and a result that omits them.
    fn late_only_turn() -> Vec<String> {
        vec![
            start("msg_01", json!({"input_tokens": 3, "output_tokens": 1})),
            delta(json!({"output_tokens": 4, "cache_read_input_tokens": 100})),
            delta(json!({"output_tokens": 9, "cache_read_input_tokens": 100,
                "cache_creation_input_tokens": 20})),
            stop(),
            start("msg_02", json!({"input_tokens": 2, "output_tokens": 1})),
            delta(json!({"output_tokens": 6, "cache_read_input_tokens": 120,
                "cache_creation_input_tokens": 0})),
            stop(),
            result(json!({"input_tokens": 5, "output_tokens": 15})),
        ]
    }

    #[test]
    fn a_late_only_cache_count_fills_the_result_once_per_message() {
        let mut parser = StreamParser::new(false);
        assert_eq!(
            usage_after(&mut parser, &late_only_turn()),
            json!({"input_tokens": 5, "output_tokens": 15,
                "cache_read_input_tokens": 220, "cache_creation_input_tokens": 20})
        );
    }

    #[test]
    fn counts_from_message_start_are_kept_and_a_repeated_start_is_one_message() {
        let mut parser = StreamParser::new(false);
        let lines = [
            start("msg_01", json!({"cache_read_input_tokens": 40})),
            start("msg_01", json!({"cache_read_input_tokens": 40})),
            delta(json!({"output_tokens": 2})),
            stop(),
            result(json!({"input_tokens": 1})),
        ];
        assert_eq!(
            usage_after(&mut parser, &lines),
            json!({"input_tokens": 1, "cache_read_input_tokens": 40})
        );
    }

    #[test]
    fn a_complete_final_report_stays_authoritative() {
        let mut parser = StreamParser::new(false);
        let mut lines = late_only_turn();
        *lines.last_mut().unwrap() = result(json!({"input_tokens": 5,
            "cache_read_input_tokens": 7, "cache_creation_input_tokens": 0}));
        assert_eq!(
            usage_after(&mut parser, &lines),
            json!({"input_tokens": 5, "cache_read_input_tokens": 7,
                "cache_creation_input_tokens": 0})
        );
    }

    #[test]
    fn a_run_without_partial_messages_is_unchanged() {
        let mut parser = StreamParser::new(false);
        let lines = [result(json!({"input_tokens": 5, "output_tokens": 1}))];
        assert_eq!(
            usage_after(&mut parser, &lines),
            json!({"input_tokens": 5, "output_tokens": 1})
        );
    }

    #[test]
    fn a_count_the_result_reports_is_kept_and_only_the_missing_one_is_filled() {
        let mut parser = StreamParser::new(false);
        let mut lines = late_only_turn();
        *lines.last_mut().unwrap() = result(json!({"input_tokens": 5,
            "cache_read_input_tokens": 7}));
        assert_eq!(
            usage_after(&mut parser, &lines),
            json!({"input_tokens": 5, "cache_read_input_tokens": 7,
                "cache_creation_input_tokens": 20})
        );
    }

    #[test]
    fn a_result_without_the_events_session_leaves_counts_unknown() {
        let mut absent = late_only_turn();
        *absent.last_mut().unwrap() = json!({"type": "result", "subtype": "success",
            "is_error": false, "result": "Done.", "usage": {"input_tokens": 5}})
        .to_string();
        let mut mismatched = late_only_turn();
        *mismatched.last_mut().unwrap() = json!({"type": "result", "subtype": "success",
            "is_error": false, "result": "Done.", "session_id": "another",
            "usage": {"input_tokens": 5}})
        .to_string();
        // Events that named no session can't be matched to any result.
        let unnamed = vec![
            json!({"type": "stream_event", "event": {"type": "message_start",
                "message": {"id": "msg_01", "usage": {"cache_read_input_tokens": 100}}}})
            .to_string(),
            json!({"type": "stream_event", "event": {"type": "message_stop"}}).to_string(),
            result(json!({"input_tokens": 5})),
        ];
        for (name, lines) in [
            ("absent", absent),
            ("mismatched", mismatched),
            ("unnamed events", unnamed),
        ] {
            let mut parser = StreamParser::new(false);
            assert_eq!(
                usage_after(&mut parser, &lines),
                json!({"input_tokens": 5}),
                "{name}"
            );
        }
    }

    #[test]
    fn a_message_that_never_reported_a_count_leaves_it_unknown() {
        let mut parser = StreamParser::new(false);
        let lines = [
            start("msg_01", json!({"cache_read_input_tokens": 100})),
            delta(json!({"cache_creation_input_tokens": 3})),
            stop(),
            // Reports neither count: not a zero.
            start("msg_02", json!({"cache_read_input_tokens": null})),
            delta(json!({"output_tokens": 6})),
            stop(),
            result(json!({"input_tokens": 5})),
        ];
        assert_eq!(usage_after(&mut parser, &lines), json!({"input_tokens": 5}));
    }

    #[test]
    fn events_that_cannot_be_matched_to_the_result_leave_counts_unknown() {
        let unfinished = vec![
            start("msg_01", json!({"cache_read_input_tokens": 100})),
            result(json!({"input_tokens": 5})),
        ];
        let falling = vec![
            start("msg_01", json!({"cache_read_input_tokens": 100})),
            delta(json!({"cache_read_input_tokens": 90})),
            stop(),
            result(json!({"input_tokens": 5})),
        ];
        let subagent = vec![
            start("msg_01", json!({"cache_read_input_tokens": 100})),
            stop(),
            json!({"type": "stream_event", "session_id": SESSION, "parent_tool_use_id": "toolu_01",
                "event": {"type": "message_start", "message": {"id": "msg_s1",
                    "usage": {"cache_read_input_tokens": 9}}}})
            .to_string(),
            result(json!({"input_tokens": 5})),
        ];
        let other_session = vec![
            json!({"type": "stream_event", "session_id": "another",
                "event": {"type": "message_start", "message": {"id": "msg_01",
                    "usage": {"cache_read_input_tokens": 100}}}})
            .to_string(),
            json!({"type": "stream_event", "session_id": "another",
                "event": {"type": "message_stop"}})
            .to_string(),
            result(json!({"input_tokens": 5})),
        ];
        let revisited = vec![
            start("msg_01", json!({"cache_read_input_tokens": 100})),
            stop(),
            start("msg_02", json!({"cache_read_input_tokens": 10})),
            stop(),
            start("msg_01", json!({"cache_read_input_tokens": 100})),
            stop(),
            result(json!({"input_tokens": 5})),
        ];
        let after_stop = vec![
            start("msg_01", json!({"cache_read_input_tokens": 100})),
            stop(),
            delta(json!({"cache_creation_input_tokens": 1})),
            result(json!({"input_tokens": 5})),
        ];
        for (name, lines) in [
            ("unfinished", unfinished),
            ("falling", falling),
            ("subagent", subagent),
            ("other session", other_session),
            ("revisited", revisited),
            ("after stop", after_stop),
        ] {
            let mut parser = StreamParser::new(false);
            assert_eq!(
                usage_after(&mut parser, &lines),
                json!({"input_tokens": 5}),
                "{name}"
            );
        }
    }

    #[test]
    fn a_later_turn_of_the_process_carries_nothing_from_an_earlier_one() {
        let mut parser = StreamParser::new(false);
        assert_eq!(
            usage_after(&mut parser, &late_only_turn())["cache_read_input_tokens"],
            220
        );
        // The next turn reuses a message id and reports no cache counts.
        let second = [
            start("msg_01", json!({"input_tokens": 1})),
            delta(json!({"output_tokens": 2})),
            stop(),
            result(json!({"input_tokens": 1, "output_tokens": 2})),
        ];
        assert_eq!(
            usage_after(&mut parser, &second),
            json!({"input_tokens": 1, "output_tokens": 2})
        );
        // A third turn's own counts, not a running sum with the first.
        let third = [
            start("msg_05", json!({})),
            delta(json!({"cache_read_input_tokens": 30})),
            stop(),
            result(json!({"input_tokens": 1})),
        ];
        assert_eq!(
            usage_after(&mut parser, &third),
            json!({"input_tokens": 1, "cache_read_input_tokens": 30})
        );
    }

    #[test]
    fn a_failed_turn_drops_its_counts() {
        let mut parser = StreamParser::new(false);
        let failed = json!({"type": "result", "subtype": "error_during_execution",
            "is_error": true, "errors": ["boom"], "session_id": SESSION})
        .to_string();
        for line in [
            start("msg_01", json!({"cache_read_input_tokens": 100})),
            stop(),
            failed,
        ] {
            parser.line(&line);
        }
        assert!(parser.ended_by_result());
        parser.next_turn();
        let lines = [result(json!({"input_tokens": 1}))];
        assert_eq!(usage_after(&mut parser, &lines), json!({"input_tokens": 1}));
    }

    #[test]
    fn a_resumed_process_starts_from_its_own_events() {
        // The first process streamed a message and died before its result;
        // the run resumes the session in a new process with a new parser.
        let mut first = StreamParser::new(false);
        first.line(&start("msg_01", json!({"cache_read_input_tokens": 100})));
        first.line(&stop());
        let mut resumed = StreamParser::new(false);
        let lines = [
            start("msg_02", json!({"cache_read_input_tokens": 25})),
            stop(),
            result(json!({"input_tokens": 1})),
        ];
        assert_eq!(
            usage_after(&mut resumed, &lines),
            json!({"input_tokens": 1, "cache_read_input_tokens": 25})
        );
    }
}
