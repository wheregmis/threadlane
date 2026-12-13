//! The sanitized failure category of a run that ended without committing (#934).
//!
//! A run's recorded `error` can hold backend text with credentials, file
//! contents or other private material, so it is never shown to agents as it
//! is. Instead a run gets one of a fixed set of [`FailureCategory`] values and
//! a retry-safe flag. The category comes from the hub's own failure kinds,
//! which it writes as fixed text, and otherwise from a fixed allow-list of
//! patterns matched against the backend text. Only the category leaves this
//! module: nothing of the matched text is ever copied.

use threadlane_core::model::{FailureCategory, RunFailureClass, RunStatus};

use crate::inbox::{LEASE_HOST_STOPPED, LEASE_RELEASED, LEASE_TIMED_OUT};
use crate::task::{SETUP_FAILED_ERROR, USAGE_LIMIT_ERROR};

/// The `error` the hub records when the backend lost the native session.
pub(crate) const SESSION_MISSING_ERROR: &str = "the backend no longer has the native session";

/// The `error` of a run stopped by the user.
const STOPPED_ERROR: &str = "stopped by the user";

/// Credentials were missing or refused. Checked first: an auth failure can
/// also mention a status code that another list matches.
const AUTHENTICATION: &[&str] = &[
    "unauthorized",
    "unauthenticated",
    "authentication",
    "invalid api key",
    "invalid x-api-key",
    "invalid_api_key",
    "api key is invalid",
    "incorrect api key",
    "not logged in",
    "please run /login",
    "login required",
    "invalid bearer token",
    "token has expired",
    "token expired",
    "oauth token",
    "invalid credentials",
    "credentials are invalid",
];

const RATE_LIMIT: &[&str] = &[
    "rate limit",
    "rate-limit",
    "rate_limit",
    "ratelimit",
    "too many requests",
    "requests per minute",
    "tokens per minute",
];

const OUTAGE: &[&str] = &[
    "overloaded",
    "internal server error",
    "bad gateway",
    "service unavailable",
    "gateway timeout",
    "temporarily unavailable",
    "server error",
    "server_error",
    "upstream error",
    "over capacity",
    "at capacity",
];

const NETWORK: &[&str] = &[
    "connection reset",
    "connection refused",
    "connection closed",
    "connection aborted",
    "connection error",
    "connection timed out",
    "econnreset",
    "econnrefused",
    "econnaborted",
    "etimedout",
    "enotfound",
    "eai_again",
    "socket hang up",
    "network error",
    "network is unreachable",
    "dns error",
    "could not resolve host",
    "failed to resolve host",
    "request timed out",
    "broken pipe",
    "tls handshake",
];

const TURN_LIMIT: &[&str] = &[
    "error_max_turns",
    "max_turns",
    "max turns",
    "maximum number of turns",
    "turn limit",
    "wall-time limit",
];

const CRASH: &[&str] = &[
    "ended without a result",
    "claude ended with",
    "exited with",
    "exit status",
    "exit code",
    "signal",
    "panicked",
    "segmentation fault",
    "core dumped",
    "killed",
    "could not read",
    "unexpected terminal backend event",
    "tool server did not connect",
    "did not load the",
    "could not start",
];

/// The only transient signals trusted after a crash wrapper: the stderr or
/// tool output a wrapper carries is arbitrary, so generic words in it say
/// nothing about the backend.
const CRASH_NETWORK: &[&str] = &[
    "econnreset",
    "econnrefused",
    "econnaborted",
    "etimedout",
    "connection reset",
];

/// The `error` the runner records when a hub request failed because the hub
/// could not be reached. Any other `hub request failed` (the hub rejected
/// the request) would fail again on retry.
const HUB_UNREACHABLE_ERROR: &str = "hub request failed during the run: hub unreachable";

/// HTTP status codes, matched only as whole words.
const RATE_LIMIT_CODES: &[&str] = &["429"];
const AUTHENTICATION_CODES: &[&str] = &["401"];
const OUTAGE_CODES: &[&str] = &["500", "502", "503", "504", "529"];

/// The category and retry-safe flag of a run with `status` and recorded
/// `error`; `None` for an active or committed run.
#[must_use]
pub fn classify_failure(status: RunStatus, error: Option<&str>) -> Option<RunFailureClass> {
    let error = error.unwrap_or_default().trim();
    let class = |category, retry_safe| {
        Some(RunFailureClass {
            category,
            retry_safe,
        })
    };
    match status {
        RunStatus::Active | RunStatus::Committed => None,
        RunStatus::Stopped => class(FailureCategory::Stopped, false),
        RunStatus::Abandoned if error == STOPPED_ERROR => class(FailureCategory::Stopped, false),
        // A lost host is the host's trouble, not the run's.
        RunStatus::Abandoned => class(FailureCategory::HostLost, true),
        RunStatus::Failed => {
            let (category, retry_safe) = failed(error);
            class(category, retry_safe)
        }
    }
}

/// The class of a run failed with `error`. A failure the hub marked as a
/// configuration failure (the backend refused the agent's setup) is one,
/// whatever its text says.
pub(crate) fn failed_run_class(error: &str, configuration: bool) -> RunFailureClass {
    if configuration {
        return RunFailureClass {
            category: FailureCategory::Configuration,
            retry_safe: false,
        };
    }
    let (category, retry_safe) = failed(error.trim());
    RunFailureClass {
        category,
        retry_safe,
    }
}

/// The class stored on a run row (`failure_category`, `retry_safe`), or for
/// a run that ended before those columns existed, its [`classify_failure`].
pub(crate) fn stored_or_classified(
    status: RunStatus,
    error: Option<&str>,
    category: Option<&str>,
    retry_safe: Option<i64>,
) -> Option<RunFailureClass> {
    match (category, retry_safe) {
        (Some(category), Some(retry_safe)) => Some(RunFailureClass {
            category: category.parse().unwrap_or(FailureCategory::Unknown),
            retry_safe: retry_safe != 0,
        }),
        _ => classify_failure(status, error),
    }
}

/// [`classify_failure`] for a failed run.
fn failed(error: &str) -> (FailureCategory, bool) {
    use FailureCategory as C;
    // The hub's and runner's own fixed text first.
    if error.is_empty() {
        return (C::Unknown, false);
    }
    if error.starts_with(SETUP_FAILED_ERROR) {
        return (C::Setup, false);
    }
    if error == USAGE_LIMIT_ERROR {
        return (C::UsageLimit, false);
    }
    if error == SESSION_MISSING_ERROR {
        return (C::SessionMissing, true);
    }
    if error.starts_with("the backend refused the run") {
        return (C::Configuration, false);
    }
    if error == "the backend could not start the run: backend not installed"
        || (error.starts_with("backend ") && error.ends_with(" is not available here"))
    {
        return (C::Configuration, false);
    }
    if error == "the backend could not start the run: backend not logged in" {
        return (C::Authentication, false);
    }
    if error.starts_with("limit exceeded") {
        return (C::TurnOrTimeLimit, false);
    }
    if [LEASE_TIMED_OUT, LEASE_HOST_STOPPED, LEASE_RELEASED].contains(&error) {
        return (C::HostLost, true);
    }
    if error == HUB_UNREACHABLE_ERROR {
        return (C::Network, true);
    }
    if error.starts_with("hub request failed during the run") {
        return (C::Unknown, false);
    }
    let text = error.to_lowercase();
    if is_crash_wrapper(&text) {
        return crashed(&text);
    }
    // Then the allow-list over backend text.
    let any = |patterns: &[&str]| patterns.iter().any(|pattern| text.contains(pattern));
    let code = |codes: &[&str]| codes.iter().any(|code| has_word(&text, code));
    if any(AUTHENTICATION) || code(AUTHENTICATION_CODES) {
        (C::Authentication, false)
    } else if any(RATE_LIMIT) || code(RATE_LIMIT_CODES) {
        (C::RateLimit, true)
    } else if any(OUTAGE) || code(OUTAGE_CODES) {
        (C::BackendOutage, true)
    } else if any(NETWORK) {
        (C::Network, true)
    } else if any(TURN_LIMIT) {
        (C::TurnOrTimeLimit, false)
    } else if any(CRASH) {
        (C::AgentCrash, false)
    } else {
        (C::Unknown, false)
    }
}

/// Whether `text` (lowercased) is a backend's crash wrapper, such as
/// `claude ended without a result (…): {stderr}` or `codex exited with …`.
fn is_crash_wrapper(text: &str) -> bool {
    let rest = text
        .strip_prefix("the backend ")
        .unwrap_or_else(|| text.split_once(' ').map_or("", |(_, rest)| rest));
    rest.starts_with("ended ") || rest.starts_with("exited ")
}

/// The class of a crash wrapper (lowercased `text`). It is an agent crash
/// unless the wrapper's own head names a turn limit, or the text carries an
/// auth failure or one of the narrow transient signals: an `API Error:
/// <code>` or a connection error code.
fn crashed(text: &str) -> (FailureCategory, bool) {
    use FailureCategory as C;
    let head = text.split_once(": ").map_or(text, |(head, _)| head);
    if TURN_LIMIT.iter().any(|pattern| head.contains(pattern)) {
        return (C::TurnOrTimeLimit, false);
    }
    if AUTHENTICATION.iter().any(|pattern| text.contains(pattern)) {
        return (C::Authentication, false);
    }
    let api_code = |codes: &[&str]| {
        text.match_indices("api error: ").any(|(at, prefix)| {
            let after = &text[at + prefix.len()..];
            codes.iter().any(|code| {
                after.starts_with(code)
                    && !after[code.len()..]
                        .chars()
                        .next()
                        .is_some_and(char::is_alphanumeric)
            })
        })
    };
    if api_code(AUTHENTICATION_CODES) {
        (C::Authentication, false)
    } else if api_code(RATE_LIMIT_CODES) {
        (C::RateLimit, true)
    } else if api_code(OUTAGE_CODES) {
        (C::BackendOutage, true)
    } else if CRASH_NETWORK.iter().any(|pattern| text.contains(pattern)) {
        (C::Network, true)
    } else {
        (C::AgentCrash, false)
    }
}

/// Whether `word` occurs in `text` with no letter or digit on either side.
fn has_word(text: &str, word: &str) -> bool {
    let alnum = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    text.match_indices(word).any(|(at, _)| {
        !alnum(text[..at].chars().next_back()) && !alnum(text[at + word.len()..].chars().next())
    })
}

#[cfg(test)]
mod tests {
    use threadlane_core::model::{FailureCategory as C, RunStatus};

    use super::classify_failure;

    fn failed(error: &str) -> (C, bool) {
        let class = classify_failure(RunStatus::Failed, Some(error)).unwrap();
        (class.category, class.retry_safe)
    }

    #[test]
    fn hub_written_failures_get_their_own_category() {
        assert_eq!(
            failed(crate::task::USAGE_LIMIT_ERROR),
            (C::UsageLimit, false)
        );
        assert_eq!(
            failed(super::SESSION_MISSING_ERROR),
            (C::SessionMissing, true)
        );
        assert_eq!(
            failed("the backend refused the run: model x is not available. Change it"),
            (C::Configuration, false)
        );
        assert_eq!(
            failed("the backend could not start the run: backend not installed"),
            (C::Configuration, false)
        );
        assert_eq!(
            failed("the backend could not start the run: backend not logged in"),
            (C::Authentication, false)
        );
        assert_eq!(
            failed("backend codex is not available here"),
            (C::Configuration, false)
        );
        assert_eq!(
            failed("limit exceeded: the run hit its wall-time limit of 3600s"),
            (C::TurnOrTimeLimit, false)
        );
        assert_eq!(
            failed(&crate::task::setup_failed_error("fetching", "no such ref")),
            (C::Setup, false)
        );
        assert_eq!(
            failed("hub request failed during the run: hub unreachable"),
            (C::Network, true)
        );
        assert_eq!(
            failed("hub request failed during the run: rejected: lane is closed"),
            (C::Unknown, false)
        );
        assert_eq!(failed(""), (C::Unknown, false));
    }

    #[test]
    fn backend_text_is_matched_against_the_allow_list() {
        let cases = [
            ("API Error: 429 {\"type\":\"error\"}", C::RateLimit, true),
            ("Rate limit reached for requests", C::RateLimit, true),
            ("API Error: 529 Overloaded", C::BackendOutage, true),
            (
                "upstream returned 503 Service Unavailable",
                C::BackendOutage,
                true,
            ),
            ("Internal server error", C::BackendOutage, true),
            ("stream error: connection reset by peer", C::Network, true),
            ("request to api failed: ETIMEDOUT", C::Network, true),
            ("API Error: 401 Invalid API key", C::Authentication, false),
            (
                "OAuth token has expired. Please run /login",
                C::Authentication,
                false,
            ),
            (
                "claude ended with error_max_turns",
                C::TurnOrTimeLimit,
                false,
            ),
            (
                "claude ended without a result (exit status: 1)",
                C::AgentCrash,
                false,
            ),
            ("codex exited with code 101", C::AgentCrash, false),
            ("something odd happened", C::Unknown, false),
        ];
        for (error, category, retry_safe) in cases {
            assert_eq!(failed(error), (category, retry_safe), "{error}");
        }
    }

    /// The stderr or tool output after a crash wrapper is arbitrary: generic
    /// words in it must not make the crash look transient.
    #[test]
    fn crash_wrappers_stay_crashes_unless_a_narrow_signal_matches() {
        let cases = [
            (
                "codex exited with code 1: test suite timed out after 600s",
                C::AgentCrash,
                false,
            ),
            (
                "claude ended without a result (exit status: 1): insufficient capacity for the requested heap",
                C::AgentCrash,
                false,
            ),
            (
                "claude ended without a result (exit status: 1): network tests failed; dns stub; 503 lines; rate limit test",
                C::AgentCrash,
                false,
            ),
            (
                "opencode exited with exit status: 1: Internal server error in fixture",
                C::AgentCrash,
                false,
            ),
            ("the backend ended without a result", C::AgentCrash, false),
            (
                "claude ended without a result (exit status: 1): API Error: 429 {\"type\":\"error\"}",
                C::RateLimit,
                true,
            ),
            (
                "claude ended without a result (exit status: 1): API Error: 529 Overloaded",
                C::BackendOutage,
                true,
            ),
            (
                "claude ended without a result (exit status: 1): API Error: 5290 lines",
                C::AgentCrash,
                false,
            ),
            (
                "codex ended without a result (exit status: 1): stream error: connection reset by peer",
                C::Network,
                true,
            ),
            (
                "claude ended without a result (exit status: 1): Invalid API key · Please run /login",
                C::Authentication,
                false,
            ),
            (
                "claude ended with error_max_turns",
                C::TurnOrTimeLimit,
                false,
            ),
        ];
        for (error, category, retry_safe) in cases {
            assert_eq!(failed(error), (category, retry_safe), "{error}");
        }
    }

    #[test]
    fn generic_words_outside_a_wrapper_are_not_transient_signals() {
        assert_eq!(failed("the test suite timed out"), (C::Unknown, false));
        assert_eq!(failed("dns stub returned nothing"), (C::Unknown, false));
        assert_eq!(failed("capacity planning doc"), (C::Unknown, false));
        assert_eq!(failed("Request timed out."), (C::Network, true));
        assert_eq!(
            failed("Overloaded, over capacity"),
            (C::BackendOutage, true)
        );
    }

    #[test]
    fn status_codes_match_only_as_whole_words() {
        assert_eq!(failed("wrote 14290 lines then failed"), (C::Unknown, false));
        assert_eq!(failed("run 4011 failed"), (C::Unknown, false));
        assert_eq!(failed("status=429"), (C::RateLimit, true));
    }

    #[test]
    fn runs_that_did_not_fail_are_classified_by_status() {
        assert_eq!(classify_failure(RunStatus::Committed, Some("x")), None);
        assert_eq!(classify_failure(RunStatus::Active, None), None);
        let stopped = classify_failure(RunStatus::Stopped, Some("stopped by the user")).unwrap();
        assert_eq!((stopped.category, stopped.retry_safe), (C::Stopped, false));
        let lost =
            classify_failure(RunStatus::Abandoned, Some(crate::inbox::LEASE_HOST_STOPPED)).unwrap();
        assert_eq!((lost.category, lost.retry_safe), (C::HostLost, true));
        let user = classify_failure(RunStatus::Abandoned, Some("stopped by the user")).unwrap();
        assert_eq!(user.category, C::Stopped);
    }

    /// Whatever a backend prints, only a fixed category comes out: no part of
    /// the text, secrets included, reaches the classification.
    #[test]
    fn secrets_in_backend_output_never_reach_the_category() {
        const SECRET: &str = "sk-ant-api03-SECRETSECRETSECRET";
        let errors = [
            format!("API Error: 401 invalid x-api-key {SECRET}"),
            format!("API Error: 429 rate limited for key {SECRET}"),
            format!("claude ended without a result (exit status: 1): ANTHROPIC_API_KEY={SECRET}"),
            format!("cat .env\nGITHUB_TOKEN={SECRET}\nprivate notes"),
            SECRET.to_owned(),
        ];
        for error in &errors {
            for status in RunStatus::ALL {
                let Some(class) = classify_failure(*status, Some(error)) else {
                    continue;
                };
                let shown = serde_json::to_string(&class).unwrap();
                assert!(!shown.contains("SECRET"), "{shown}");
                assert!(!shown.contains("private"), "{shown}");
                assert!(C::ALL.iter().any(|c| shown.contains(c.as_str())), "{shown}");
                assert!(!class.category.label().contains("SECRET"));
            }
        }
    }
}

/// The columns `reclaim_lane` and `fail_run` write, read back as they are,
/// and the read-time fallback for a row that ended before #934.
#[cfg(test)]
mod stored {
    use std::sync::Arc;

    use threadlane_core::ids::LaneId;
    use threadlane_core::model::FailureCategory as C;
    use threadlane_core::store::SessionStore;
    use threadlane_core::time::{SystemClock, Timestamp};

    use crate::db::query_all;
    use crate::inbox::{LEASE_RELEASED, LeaseEnd, reclaim_lane};
    use crate::row::Cols;
    use crate::{Bootstrap, HubDb};

    #[tokio::test]
    async fn reclaim_writes_both_branches_and_old_rows_fall_back() {
        let db = HubDb::open_in_memory(&Bootstrap::default(), Arc::new(SystemClock))
            .await
            .unwrap();
        let tx = db.db.begin().await.unwrap();
        // Run 1 is under the cancelled lease (the user stopped it), run 2
        // under a later lease, each reclaimed in turn. Run 3 failed before the columns existed, and
        // run 4's stored class disagrees with its text, so only a read of
        // the columns gives it back.
        let seed = |sql: &'static str| {
            let conn = tx.conn();
            async move { conn.execute_batch(sql).await.unwrap() }
        };
        let reclaim = || {
            reclaim_lane(
                tx.conn(),
                LaneId(1),
                LeaseEnd::Released,
                Timestamp::from_millis(10),
            )
        };
        seed(
            "UPDATE lanes SET cancelled_epoch = 1 WHERE id = 1;
             INSERT INTO sessions(id,lane_id,status,created_at,last_active_at)
               VALUES(1,1,'open',0,0);
             INSERT INTO runs(id,lane_id,session_id,machine_id,lease_epoch,status,started_at,ended_at,error,failure_category,retry_safe)
               VALUES(1,1,1,1,1,'active',1,NULL,NULL,NULL,NULL),
                     (3,1,1,1,0,'failed',3,4,'API Error: 429 slow down',NULL,NULL),
                     (4,1,1,1,0,'failed',5,6,'API Error: 429 slow down','authentication',0);",
        )
        .await;
        reclaim().await.unwrap();
        seed(
            "INSERT INTO runs(id,lane_id,session_id,machine_id,lease_epoch,status,started_at)
               VALUES(2,1,1,1,2,'active',2);",
        )
        .await;
        reclaim().await.unwrap();
        let columns = query_all(
            tx.conn(),
            "SELECT id, status, error, failure_category, retry_safe FROM runs ORDER BY id",
            (),
            |row| {
                let row = Cols(row);
                Ok((
                    row.i64(0)?,
                    row.text(1)?,
                    row.opt_text(2)?,
                    row.opt_text(3)?,
                    row.opt_i64(4)?,
                ))
            },
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();
        let text = |s: &str| Some(s.to_owned());
        assert_eq!(
            columns[..2],
            [
                (
                    1,
                    "stopped".to_owned(),
                    text("stopped by the user"),
                    text("stopped"),
                    Some(0)
                ),
                (
                    2,
                    "abandoned".to_owned(),
                    text(LEASE_RELEASED),
                    text("host_lost"),
                    Some(1)
                ),
            ]
        );
        assert_eq!((columns[2].3.as_deref(), columns[2].4), (None, None));

        let runs = db.lane_runs(LaneId(1)).await.unwrap();
        let class = |id: i64| {
            let run = runs.iter().find(|run| run.id.get() == id).unwrap();
            let failure = run.failure.unwrap();
            (failure.category, failure.retry_safe)
        };
        assert_eq!(class(1), (C::Stopped, false));
        assert_eq!(class(2), (C::HostLost, true));
        assert_eq!(class(3), (C::RateLimit, true), "the pre-#934 fallback");
        assert_eq!(class(4), (C::Authentication, false), "the stored columns");
    }
}
