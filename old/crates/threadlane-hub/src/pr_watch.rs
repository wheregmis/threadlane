//! A routine's read-only watch of one pull request (#910).
//!
//! Before a watched routine fires, the hub reads the pull request's head,
//! state, check runs and reviews through the GitHub source (GETs only, with
//! the login `gh` already has). The [`read`] snapshot is compared with the
//! one the routine's last scheduled occurrence recorded, and that counts
//! only if a run consumed that occurrence and committed: a first check, a
//! changed snapshot, a failed read, or an earlier run that failed or has not
//! finished all wake the lead as an ordinary routine does. Only an exact
//! match is logged as checked, with no change, and wakes nothing.

use serde::Serialize;
use serde_json::{Value as Json, json};
use threadlane_core::github::GithubSource;
use threadlane_core::model::PrWatch;

/// What decides whether anything changed: never the computed
/// `mergeable_state`, which GitHub fills in lazily and so flaps.
#[derive(Serialize)]
struct Snapshot {
    head: String,
    state: String,
    merged: bool,
    draft: bool,
    /// Each check run as `[name, conclusion]`, `running` while unfinished,
    /// sorted.
    checks: Vec<(String, String)>,
    /// Each review as `[id, state]`, sorted.
    reviews: Vec<(String, String)>,
}

/// The pull request as it now stands, as canonical JSON text, or why it
/// could not be read. A missing pull request or reviews list is an error,
/// never an empty snapshot.
pub(crate) async fn read(github: &dyn GithubSource, watch: &PrWatch) -> Result<String, String> {
    let state = github
        .pull_request_state(&watch.repository, watch.number)
        .await
        .map_err(|error| error.to_string())?;
    let path = format!(
        "repos/{}/pulls/{}/reviews?per_page=100",
        watch.repository, watch.number
    );
    let reviews = github
        .read(&path)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| format!("GitHub has no reviews list for {watch}"))?;
    let reviews = reviews
        .as_array()
        .ok_or_else(|| format!("GitHub answered {watch}'s reviews with something else"))?;
    snapshot(&state, reviews)
}

fn snapshot(
    state: &threadlane_core::github::PullRequestState,
    reviews: &[Json],
) -> Result<String, String> {
    let mut checks: Vec<(String, String)> = state
        .checks
        .iter()
        .map(|check| {
            (
                check.name.clone(),
                check.conclusion.clone().unwrap_or_else(|| "running".into()),
            )
        })
        .collect();
    checks.sort();
    let mut reviews: Vec<(String, String)> = reviews
        .iter()
        .map(|review| {
            let id = match &review["id"] {
                Json::Number(number) => number.to_string(),
                Json::String(text) => text.clone(),
                _ => String::new(),
            };
            let state = review["state"].as_str().unwrap_or_default().to_owned();
            (id, state)
        })
        .collect();
    reviews.sort();
    serde_json::to_string(&Snapshot {
        head: state.head_sha.clone(),
        state: state.state.clone(),
        merged: state.merged,
        draft: state.draft,
        checks,
        reviews,
    })
    .map_err(|error| error.to_string())
}

/// What an occurrence records of its watch: the pull request, and the
/// snapshot read or why there is none.
pub(crate) fn note(watch: &PrWatch, read: &Result<String, String>) -> Json {
    match read {
        Ok(snapshot) => json!({
            "repository": watch.repository, "number": watch.number, "snapshot": snapshot,
        }),
        Err(error) => json!({
            "repository": watch.repository, "number": watch.number, "error": error,
        }),
    }
}

#[cfg(test)]
mod tests {
    use threadlane_core::github::{CheckRun, PullRequestState};

    use super::*;

    fn state(head: &str, checks: &[(&str, Option<&str>)]) -> PullRequestState {
        PullRequestState {
            head_repository: "acme/api".into(),
            head_ref: "feature".into(),
            base_ref: "main".into(),
            head_sha: head.into(),
            draft: false,
            mergeable_state: "unknown".into(),
            checks: checks
                .iter()
                .map(|(name, conclusion)| CheckRun {
                    name: (*name).into(),
                    conclusion: conclusion.map(str::to_owned),
                })
                .collect(),
            url: "https://github.com/acme/api/pull/7".into(),
            state: "open".into(),
            merged: false,
        }
    }

    #[test]
    fn the_snapshot_ignores_order_and_mergeability_but_not_results() {
        let reviews = [
            json!({"id": 2, "state": "APPROVED"}),
            json!({"id": 1, "state": "COMMENTED"}),
        ];
        let a = snapshot(
            &state("abc", &[("test", Some("success")), ("lint", None)]),
            &reviews,
        );
        let mut flapped = state("abc", &[("lint", None), ("test", Some("success"))]);
        flapped.mergeable_state = "clean".into();
        let mut reordered = reviews.clone();
        reordered.reverse();
        assert_eq!(a, snapshot(&flapped, &reordered));

        let finished = snapshot(
            &state(
                "abc",
                &[("test", Some("success")), ("lint", Some("failure"))],
            ),
            &reviews,
        );
        assert_ne!(a, finished, "a same-head check result is a change");
        let pushed = snapshot(
            &state("def", &[("test", Some("success")), ("lint", None)]),
            &reviews,
        );
        assert_ne!(a, pushed, "a new head is a change");
        let reviewed = snapshot(
            &state("abc", &[("test", Some("success")), ("lint", None)]),
            &[
                json!({"id": 2, "state": "APPROVED"}),
                json!({"id": 1, "state": "CHANGES_REQUESTED"}),
            ],
        );
        assert_ne!(a, reviewed, "a review is a change");
    }

    #[test]
    fn a_note_keeps_the_error_apart_from_a_snapshot() {
        let watch: PrWatch = "acme/api#7".parse().unwrap();
        let failed = note(&watch, &Err("gh: HTTP 403".into()));
        assert_eq!(failed["error"], "gh: HTTP 403");
        assert!(failed.get("snapshot").is_none());
        let read = note(&watch, &Ok("{}".into()));
        assert_eq!(read["snapshot"], "{}");
        assert_eq!(read["number"], 7);
    }
}
