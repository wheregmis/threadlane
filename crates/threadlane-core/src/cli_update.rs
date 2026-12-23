//! Keeping the backend CLIs current (T-0890): each CLI's installed version
//! beside the newest published one, and running the CLI's own update command
//! when the owner asks. Newer CLI versions list newer models, so an old CLI
//! hides them from Sync models.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::backend::BackendError;
use crate::model::BackendKind;

/// How long a CLI's own update command may run before it is stopped.
pub const UPDATE_TIMEOUT: Duration = Duration::from_secs(600);

/// How long reading the newest published version may take. A slow or
/// unreachable registry leaves the newest version unknown.
pub const LATEST_TIMEOUT: Duration = Duration::from_secs(10);

/// One backend CLI on the hub's machine: what is installed, the newest
/// published version, and how the last update the owner asked for went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliVersion {
    pub backend: BackendKind,
    /// `None` when the CLI is not installed or could not report its version.
    pub installed: Option<String>,
    /// `None` when unknown: the CLI is published nowhere the hub reads, or
    /// the registry could not be reached.
    pub latest: Option<String>,
    /// Whether the hub can run the CLI's own update command.
    pub updatable: bool,
    /// The last update the owner asked for since the hub started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update: Option<CliUpdate>,
}

impl CliVersion {
    /// Whether a newer version is published and the hub can install it.
    #[must_use]
    pub fn update_available(&self) -> bool {
        self.updatable
            && match (&self.installed, &self.latest) {
                (Some(installed), Some(latest)) => is_newer_version(installed, latest),
                _ => false,
            }
    }
}

/// How an update the owner asked for is going.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum CliUpdate {
    Running,
    /// Finished; `version` is what the CLI reports afterwards.
    Done {
        version: Option<String>,
    },
    Failed {
        error: String,
    },
}

/// The numeric parts of a version as CLIs print it (`2.1.325`,
/// `v0.167.0`, `2.1.325 (Claude Code)`), and whether it is a pre-release.
/// `None` when it does not start with a dotted number.
fn parse(version: &str) -> Option<(Vec<u64>, bool)> {
    let word = version.split_whitespace().next()?;
    let word = word.strip_prefix('v').unwrap_or(word);
    let (release, pre) = match word.find(['-', '+']) {
        Some(at) => (&word[..at], word[at..].starts_with('-')),
        None => (word, false),
    };
    let parts = release
        .split('.')
        .map(|part| part.parse::<u64>().ok())
        .collect::<Option<Vec<_>>>()?;
    Some((parts, pre))
}

/// Whether `latest` is a newer release than `installed`. Anything that does
/// not read as a version, and any pre-release `latest`, is never newer: the
/// owner is not asked to update on a guess.
#[must_use]
pub fn is_newer_version(installed: &str, latest: &str) -> bool {
    let (Some((mut have, have_pre)), Some((mut new, new_pre))) = (parse(installed), parse(latest))
    else {
        return false;
    };
    if new_pre {
        return false;
    }
    let len = have.len().max(new.len());
    have.resize(len, 0);
    new.resize(len, 0);
    match new.cmp(&have) {
        std::cmp::Ordering::Greater => true,
        // The release after the pre-release installed.
        std::cmp::Ordering::Equal => have_pre,
        std::cmp::Ordering::Less => false,
    }
}

/// Whether an update left the CLI where it was: `after` reads as a
/// version whose numbers are no higher than `before`'s. False when either
/// does not read as a version, so an update is never called a no-op on a
/// guess.
#[must_use]
pub fn update_left_version(before: &str, after: &str) -> bool {
    let (Some((mut was, _)), Some((mut now, _))) = (parse(before), parse(after)) else {
        return false;
    };
    let len = was.len().max(now.len());
    was.resize(len, 0);
    now.resize(len, 0);
    now <= was
}

/// Where the npm registry answers with the newest release of `package`.
#[must_use]
pub fn npm_latest_url(package: &str) -> String {
    format!("https://registry.npmjs.org/{package}/latest")
}

/// The version in the npm registry's answer for a package's newest release.
#[must_use]
pub fn npm_latest_version(body: &str) -> Option<String> {
    serde_json::from_str::<Json>(body)
        .ok()?
        .get("version")?
        .as_str()
        .filter(|version| parse(version).is_some())
        .map(str::to_owned)
}

/// Runs a CLI's own update command to the end. A failure carries the last
/// lines the command printed, so the owner can see why.
///
/// # Errors
/// The CLI is missing, the command fails, or it runs past [`UPDATE_TIMEOUT`].
pub async fn run_update(
    mut command: tokio::process::Command,
    label: &str,
) -> Result<(), BackendError> {
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let output = match tokio::time::timeout(UPDATE_TIMEOUT, command.output()).await {
        Err(_) => return Err(BackendError::Timeout),
        Ok(Err(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(BackendError::NotInstalled);
        }
        Ok(Err(error)) => return Err(BackendError::Failed(format!("{label}: {error}"))),
        Ok(Ok(output)) => output,
    };
    if output.status.success() {
        return Ok(());
    }
    let printed = [&output.stderr, &output.stdout]
        .into_iter()
        .map(|bytes| String::from_utf8_lossy(bytes).trim().to_owned())
        .find(|text| !text.is_empty())
        .unwrap_or_default();
    let tail = printed.lines().rev().take(3).collect::<Vec<_>>();
    let tail = tail.into_iter().rev().collect::<Vec<_>>().join(" ");
    Err(BackendError::Failed(if tail.is_empty() {
        format!("{label} failed ({})", output.status)
    } else {
        format!("{label} failed ({}): {tail}", output.status)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_that_did_not_move_the_version_is_told_apart() {
        assert!(update_left_version("2.1.352", "2.1.352"));
        assert!(update_left_version("2.1.352", "2.1.352 (Claude Code)"));
        assert!(update_left_version("v0.180", "0.180.0"));
        assert!(update_left_version("2.1.352", "2.1.300"));
        assert!(!update_left_version("2.1.352", "2.1.357"));
        // A pre-release with higher numbers moved.
        assert!(!update_left_version("2.1.352", "2.2.0-beta.1"));
        // Not a version: never called a no-op.
        assert!(!update_left_version("2.1.352", "unknown"));
        assert!(!update_left_version("", "2.1.352"));
    }

    #[test]
    fn newer_versions_are_found_part_by_part() {
        assert!(is_newer_version("2.1.325", "2.1.357"));
        assert!(is_newer_version("2.1.325 (Claude Code)", "2.2.0"));
        assert!(is_newer_version("0.166.0", "0.180.0"));
        assert!(is_newer_version("v1.9", "1.10"));
        assert!(is_newer_version("1.6", "1.6.1"));
        assert!(!is_newer_version("2.1.357", "2.1.357"));
        assert!(!is_newer_version("1.6.0", "1.6"));
        assert!(!is_newer_version("2.2.0", "2.1.999"));
        assert!(!is_newer_version("1.10", "1.9"));
    }

    #[test]
    fn pre_releases_and_unreadable_versions_never_ask() {
        assert!(!is_newer_version("1.0.0", "2.0.0-beta.1"));
        assert!(is_newer_version("2.0.0-beta.1", "2.0.0"));
        assert!(!is_newer_version("unknown", "2.0.0"));
        assert!(!is_newer_version("2.0.0", "latest"));
        assert!(!is_newer_version("", "1.0.0"));
        assert!(!is_newer_version("1.x", "2.0"));
    }

    #[test]
    fn an_update_is_available_only_when_newer_and_installable() {
        let mut version = CliVersion {
            backend: BackendKind::Claude,
            installed: Some("2.1.325".into()),
            latest: Some("2.1.357".into()),
            updatable: true,
            update: None,
        };
        assert!(version.update_available());
        version.updatable = false;
        assert!(!version.update_available());
        version.updatable = true;
        version.latest = None;
        assert!(!version.update_available());
        version.latest = Some("2.1.357".into());
        version.installed = None;
        assert!(!version.update_available());
    }

    #[test]
    fn the_registry_answer_gives_the_newest_version() {
        assert_eq!(
            npm_latest_version(r#"{"name":"@openai/codex","version":"0.180.0","dist":{}}"#),
            Some("0.180.0".into())
        );
        assert_eq!(npm_latest_version(r#"{"error":"Not found"}"#), None);
        assert_eq!(npm_latest_version(r#"{"version":"next"}"#), None);
        assert_eq!(npm_latest_version("<html>"), None);
        assert_eq!(
            npm_latest_url("@anthropic-ai/claude-code"),
            "https://registry.npmjs.org/@anthropic-ai/claude-code/latest"
        );
    }

    #[test]
    fn versions_cross_the_protocol_with_their_update_state() {
        let version = CliVersion {
            backend: BackendKind::Codex,
            installed: Some("0.166.0".into()),
            latest: None,
            updatable: true,
            update: Some(CliUpdate::Failed {
                error: "no network".into(),
            }),
        };
        let json = serde_json::to_value(&version).unwrap();
        assert_eq!(json["update"]["state"], "failed");
        assert_eq!(serde_json::from_value::<CliVersion>(json).unwrap(), version);
        let bare: CliVersion = serde_json::from_str(
            r#"{"backend":"claude","installed":null,"latest":null,"updatable":false}"#,
        )
        .unwrap();
        assert_eq!(bare.update, None);
    }

    #[tokio::test]
    async fn a_failed_update_reports_what_the_cli_printed() {
        let mut ok = tokio::process::Command::new("sh");
        ok.args(["-c", "echo updated"]);
        assert_eq!(run_update(ok, "fake update").await, Ok(()));

        let mut failing = tokio::process::Command::new("sh");
        failing.args(["-c", "echo one; echo 'permission denied' >&2; exit 3"]);
        let Err(BackendError::Failed(error)) = run_update(failing, "fake update").await else {
            panic!("the update should fail");
        };
        assert!(error.starts_with("fake update failed"), "{error}");
        assert!(error.ends_with("permission denied"), "{error}");

        let missing = tokio::process::Command::new("/nonexistent/threadlane-cli");
        assert_eq!(
            run_update(missing, "fake update").await,
            Err(BackendError::NotInstalled)
        );
    }
}
