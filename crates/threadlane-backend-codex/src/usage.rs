//! The ChatGPT plan's Codex usage, read with Codex's own login.
//!
//! The endpoint is the one Codex's `/status` uses; it is not a documented
//! API, so anything unexpected reads as no usage. An API-key login has no
//! plan limits and reads as none.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value as Json;
use threadlane_core::backend::UsageWindow;
use threadlane_core::time::Timestamp;

const URL: &str = "https://chatgpt.com/backend-api/wham/usage";

pub(crate) async fn read(home: Option<&Path>) -> Vec<UsageWindow> {
    match body(home).await {
        Some(body) => parse(&body, now_secs()),
        None => Vec::new(),
    }
}

/// What the usage endpoint answers for the login in `home`, if that is a
/// ChatGPT login and the endpoint answers.
pub(crate) async fn body(home: Option<&Path>) -> Option<String> {
    let path = home
        .map(Path::to_path_buf)
        .or_else(|| std::env::var_os("CODEX_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".codex")))?;
    let saved = tokio::fs::read_to_string(path.join("auth.json"))
        .await
        .ok()?;
    let login = serde_json::from_str::<Json>(&saved)
        .ok()
        .and_then(|saved| login(&saved))?;
    match tokio::task::spawn_blocking(move || fetch(&login)).await {
        Ok(Ok(body)) => Some(body),
        Ok(Err(error)) => {
            tracing::debug!(%error, "could not read Codex usage");
            None
        }
        Err(_) => None,
    }
}

/// The access token and account id of a ChatGPT login.
fn login(saved: &Json) -> Option<(String, Option<String>)> {
    let tokens = saved.get("tokens")?;
    let token = tokens.get("access_token")?.as_str()?.to_owned();
    let account = tokens
        .get("account_id")
        .and_then(Json::as_str)
        .map(str::to_owned);
    Some((token, account))
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
        })
}

fn fetch((token, account): &(String, Option<String>)) -> Result<String, ureq::Error> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into();
    let mut request = agent
        .get(URL)
        .header("Authorization", &format!("Bearer {token}"));
    if let Some(account) = account {
        request = request.header("ChatGPT-Account-Id", account);
    }
    request
        .call()?
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_string()
}

fn parse(body: &str, now_secs: i64) -> Vec<UsageWindow> {
    windows(body, now_secs)
        .into_iter()
        .map(|window| UsageWindow::new(window.label, window.used, window.resets_at))
        .collect()
}

/// When the account can run again, if `body` says which plan limit was
/// reached: the reset of the window that is used up, or the later one when
/// both are. `None` when no window is used up (the limit reached is another
/// one, such as a single model's), or when a used-up window names no reset
/// or one that has passed or is more than [`crate::reset::FURTHEST`] away,
/// so the read does not settle it.
pub(crate) fn exhausted_until(body: &str, now_secs: i64) -> Option<Timestamp> {
    let now = Timestamp::from_millis(now_secs.saturating_mul(1000));
    let mut until = None;
    // The unrounded percentage: 99.6 is not a limit reached.
    for window in windows(body, now_secs)
        .into_iter()
        .filter(|window| window.used >= 100.0)
    {
        let resets_at = window
            .resets_at
            .filter(|at| *at > now && *at <= now + crate::reset::FURTHEST)?;
        until = until.max(Some(resets_at));
    }
    until
}

/// One window of the plan's limits, as the endpoint gives it.
struct Window {
    label: String,
    used: f64,
    resets_at: Option<Timestamp>,
}

fn windows(body: &str, now_secs: i64) -> Vec<Window> {
    let Ok(usage) = serde_json::from_str::<Json>(body) else {
        return Vec::new();
    };
    let Some(limits) = usage.get("rate_limit") else {
        return Vec::new();
    };
    ["primary_window", "secondary_window"]
        .iter()
        .filter_map(|key| {
            let window = limits.get(key)?;
            let used = window.get("used_percent")?.as_f64()?;
            let resets_at = window
                .get("reset_at")
                .and_then(Json::as_i64)
                .or_else(|| {
                    let after = window.get("reset_after_seconds")?.as_i64()?;
                    Some(now_secs + after)
                })
                .map(|secs| Timestamp::from_millis(secs.saturating_mul(1000)));
            let label = window
                .get("limit_window_seconds")
                .and_then(Json::as_i64)
                .map_or_else(|| (*key).to_owned(), label);
            Some(Window {
                label,
                used,
                resets_at,
            })
        })
        .collect()
}

/// `5-hour`, `Weekly`, or the window's length.
fn label(seconds: i64) -> String {
    match seconds {
        604_800 => "Weekly".to_owned(),
        s if s % 86_400 == 0 => format!("{}-day", s / 86_400),
        s => format!("{}-hour", (s + 1_799) / 3_600),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_the_primary_and_secondary_windows() {
        let body = json!({"plan_type": "plus", "rate_limit": {
            "primary_window": {"used_percent": 12, "limit_window_seconds": 18_000, "reset_after_seconds": 60},
            "secondary_window": {"used_percent": 40.4, "limit_window_seconds": 604_800, "reset_at": 1_800_000_000},
        }})
        .to_string();
        assert_eq!(
            parse(&body, 1_000),
            [
                UsageWindow {
                    label: "5-hour".into(),
                    used_percent: 12,
                    resets_at: Some(Timestamp::from_millis(1_060_000)),
                },
                UsageWindow {
                    label: "Weekly".into(),
                    used_percent: 40,
                    resets_at: Some(Timestamp::from_millis(1_800_000_000_000)),
                },
            ]
        );
        assert!(parse(&json!({"rate_limit": null}).to_string(), 0).is_empty());
    }

    #[test]
    fn a_used_up_window_says_when_the_account_can_run_again() {
        let usage = |primary: Json, secondary: Json| {
            json!({"rate_limit": {"primary_window": primary, "secondary_window": secondary}})
                .to_string()
        };
        let at = |secs: i64| Some(Timestamp::from_millis(secs * 1000));
        // The weekly limit is the one reached; the 5-hour window is not.
        let weekly = usage(
            json!({"used_percent": 31, "limit_window_seconds": 18_000, "reset_at": 2_000}),
            json!({"used_percent": 100, "limit_window_seconds": 604_800, "reset_at": 500_000}),
        );
        assert_eq!(exhausted_until(&weekly, 1_000), at(500_000));
        // Both used up: the account runs again once the later one resets.
        let both = usage(
            json!({"used_percent": 100, "reset_after_seconds": 60}),
            json!({"used_percent": 104.5, "reset_at": 500_000}),
        );
        assert_eq!(exhausted_until(&both, 1_000), at(500_000));
        let five_hour = usage(
            json!({"used_percent": 100, "reset_after_seconds": 60}),
            json!({"used_percent": 40, "reset_at": 500_000}),
        );
        assert_eq!(exhausted_until(&five_hour, 1_000), at(1_060));

        // No window is used up, so the limit reached is not one of these.
        let neither = usage(
            json!({"used_percent": 99.6, "reset_at": 2_000}),
            json!({"used_percent": 40, "reset_at": 500_000}),
        );
        assert_eq!(exhausted_until(&neither, 1_000), None);
        // A used-up window without a reset, or with one already past.
        let unknown = usage(
            json!({"used_percent": 100}),
            json!({"used_percent": 100, "reset_at": 500_000}),
        );
        assert_eq!(exhausted_until(&unknown, 1_000), None);
        let stale = usage(
            json!({"used_percent": 20, "reset_at": 2_000}),
            json!({"used_percent": 100, "reset_at": 900}),
        );
        assert_eq!(exhausted_until(&stale, 1_000), None);
        // Ten days away at most: further is no plan window, so not believed.
        let ten_days = 10 * 86_400;
        let within = usage(
            json!({"used_percent": 20, "reset_at": 2_000}),
            json!({"used_percent": 100, "reset_at": 1_000 + ten_days}),
        );
        assert_eq!(exhausted_until(&within, 1_000), at(1_000 + ten_days));
        let beyond = usage(
            json!({"used_percent": 20, "reset_at": 2_000}),
            json!({"used_percent": 100, "reset_at": 1_000 + ten_days + 1}),
        );
        assert_eq!(exhausted_until(&beyond, 1_000), None);
        // A wrong unit puts it years away.
        let millis = usage(
            json!({"used_percent": 100, "reset_at": 500_000_000}),
            json!({"used_percent": 40, "reset_at": 2_000}),
        );
        assert_eq!(exhausted_until(&millis, 1_000), None);
        assert_eq!(exhausted_until("not json", 1_000), None);
        assert_eq!(
            exhausted_until(&json!({"rate_limit": null}).to_string(), 1_000),
            None
        );
    }

    #[test]
    fn an_api_key_login_has_no_plan_to_read() {
        assert_eq!(
            login(&json!({"OPENAI_API_KEY": "sk-x", "tokens": null})),
            None
        );
        assert_eq!(
            login(&json!({"tokens": {"access_token": "t", "account_id": "a"}})),
            Some(("t".into(), Some("a".into())))
        );
    }

    /// Reads this machine's real login: `cargo test -p threadlane-backend-codex -- --ignored live_usage`.
    #[tokio::test]
    #[ignore = "calls the provider with this machine's login"]
    async fn live_usage() {
        let usage = read(None).await;
        println!("{usage:?}");
        assert!(
            !usage.is_empty(),
            "no usage read; is codex logged in to a subscription?"
        );
    }
}
