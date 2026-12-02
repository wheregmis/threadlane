//! The Claude subscription's plan usage, read with Claude Code's own login.
//!
//! The endpoint is the one Claude Code's `/usage` uses; it is not a
//! documented API, so anything unexpected reads as no usage.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value as Json;
use threadlane_core::backend::UsageWindow;
use threadlane_core::time::Timestamp;

const URL: &str = "https://api.anthropic.com/api/oauth/usage";
const KEYCHAIN_SERVICE: &str = "Claude Code-credentials";

/// The windows Claude reports, in the order shown.
const WINDOWS: [(&str, &str); 4] = [
    ("five_hour", "5-hour"),
    ("seven_day", "Weekly"),
    ("seven_day_opus", "Weekly Opus"),
    ("seven_day_sonnet", "Weekly Sonnet"),
];

pub(crate) async fn read(config_dir: Option<&Path>) -> Vec<UsageWindow> {
    let Some(token) = access_token(config_dir).await else {
        return Vec::new();
    };
    let body = tokio::task::spawn_blocking(move || fetch(&token)).await;
    match body {
        Ok(Ok(body)) => parse(&body),
        Ok(Err(error)) => {
            tracing::debug!(%error, "could not read Claude usage");
            Vec::new()
        }
        Err(_) => Vec::new(),
    }
}

/// The unexpired OAuth access token Claude Code saved. Never refreshes it:
/// refreshing would rotate the token Claude Code holds.
async fn access_token(config_dir: Option<&Path>) -> Option<String> {
    let saved = match config_dir {
        Some(dir) => tokio::fs::read_to_string(dir.join(".credentials.json"))
            .await
            .ok(),
        None => match keychain().await {
            Some(saved) => Some(saved),
            None => tokio::fs::read_to_string(home()?.join(".claude/.credentials.json"))
                .await
                .ok(),
        },
    }?;
    token_from(&serde_json::from_str(&saved).ok()?, now_millis())
}

fn token_from(saved: &Json, now_millis: i64) -> Option<String> {
    let oauth = saved.get("claudeAiOauth")?;
    let expired = oauth
        .get("expiresAt")
        .and_then(Json::as_i64)
        .is_some_and(|at| at <= now_millis);
    (!expired).then(|| oauth.get("accessToken")?.as_str().map(str::to_owned))?
}

// shortcut: a membership with its own CLAUDE_CONFIG_DIR is read from its
// credentials file only, not its hashed Keychain entry; add that if one shows empty.
async fn keychain() -> Option<String> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    // Claude Code saves its login under the user's name; an older login can
    // linger under another account, so an unnamed lookup may find that one.
    let user = std::env::var("USER").ok()?;
    let output = tokio::process::Command::new("security")
        .args([
            "find-generic-password",
            "-s",
            KEYCHAIN_SERVICE,
            "-a",
            &user,
            "-w",
        ])
        .kill_on_drop(true)
        .output()
        .await
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8(output.stdout).ok())?
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
        })
}

fn fetch(token: &str) -> Result<String, ureq::Error> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into();
    agent
        .get(URL)
        .header("Authorization", &format!("Bearer {token}"))
        .header("anthropic-beta", "oauth-2025-04-20")
        .call()?
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_string()
}

fn parse(body: &str) -> Vec<UsageWindow> {
    let Ok(usage) = serde_json::from_str::<Json>(body) else {
        return Vec::new();
    };
    WINDOWS
        .iter()
        .filter_map(|(key, label)| {
            let window = usage.get(key)?;
            let used = window.get("utilization")?.as_f64()?;
            let resets_at = window
                .get("resets_at")
                .and_then(Json::as_str)
                .and_then(|at| at.parse::<jiff::Timestamp>().ok())
                .map(|at| Timestamp::from_millis(at.as_millisecond()));
            Some(UsageWindow::new(*label, used, resets_at))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_the_windows_claude_reports_and_skips_empty_ones() {
        let body = json!({
            "five_hour": {"utilization": 9.6, "resets_at": "2026-12-02T10:00:00.123+00:00"},
            "seven_day": {"utilization": 40.0, "resets_at": null},
            "seven_day_opus": null,
        })
        .to_string();
        assert_eq!(
            parse(&body),
            [
                UsageWindow {
                    label: "5-hour".into(),
                    used_percent: 10,
                    resets_at: Some(Timestamp::from_millis(1_796_205_600_123)),
                },
                UsageWindow {
                    label: "Weekly".into(),
                    used_percent: 40,
                    resets_at: None,
                },
            ]
        );
        assert!(parse("not json").is_empty());
    }

    #[test]
    fn an_expired_or_missing_login_has_no_token() {
        let saved = json!({"claudeAiOauth": {"accessToken": "t", "expiresAt": 2_000}});
        assert_eq!(token_from(&saved, 1_000).as_deref(), Some("t"));
        assert_eq!(token_from(&saved, 2_000), None);
        assert_eq!(token_from(&json!({}), 0), None);
    }

    /// Reads this machine's real login: `cargo test -p threadlane-backend-claude -- --ignored live_usage`.
    #[tokio::test]
    #[ignore = "calls the provider with this machine's login"]
    async fn live_usage() {
        let usage = read(None).await;
        println!("{usage:?}");
        assert!(
            !usage.is_empty(),
            "no usage read; is claude logged in to a subscription?"
        );
    }
}
