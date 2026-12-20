//! A project's pull request title convention (#1001).
//!
//! Release tooling such as Release Please builds its notes and version bumps
//! from conventional-commit prefixes in merged pull request titles, so a
//! task's pull request without one is invisible to it. A project records the
//! prefixes it accepts as one line of its instructions,
//! `project/instructions.md`:
//!
//! ```text
//! PR title prefixes: feat, fix, chore, docs, refactor, perf, test, ci, build
//! ```
//!
//! The line is loaded into every run with the rest of the instructions, and
//! a task run that works in a repository is also told the form in its
//! prompt. A task's `open_pull_request`, its `edit_pull_request` of a title
//! and its `mark_ready` are refused, with a message the agent can act on,
//! when the title is not `<prefix>[(scope)][!]: <summary>`. Only pull
//! requests from a task branch are checked: Release Please's own pull
//! requests, and any other not opened from a task, are never blocked.

use serde_json::Value as Json;
use threadlane_core::forge::{EDIT_PULL_REQUEST, MARK_READY, OPEN_PULL_REQUEST};
use threadlane_core::github::GithubSource;
use threadlane_core::ids::ProjectId;
use threadlane_core::model::Lane;
use threadlane_core::store::{MemoryStore, StoreResult};
use threadlane_core::tools::ToolError;
use threadlane_core::workspace::branch_task;
use threadlane_store::HubDb;

use crate::error::tool_error;

/// The instructions line that records the convention, compared without case.
pub(crate) const LINE: &str = "PR title prefixes:";

/// The prefixes a project's pull request titles must start with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Convention {
    prefixes: Vec<String>,
}

/// The convention `instructions` record on the first [`LINE`] that names
/// one, which may be a list item or in bold; `None` when no such line names
/// a valid prefix.
///
/// Each line is read on its own by [`parse_prefixes`], so a line that records
/// nothing, such as an ambiguous draft, does not hide a later one that does.
pub(crate) fn convention(instructions: &str) -> Option<Convention> {
    instructions.lines().find_map(|line| {
        let line = line
            .trim()
            .trim_start_matches(['-', '*', '+'])
            .trim_start()
            .trim_start_matches("**");
        let head = line.get(..LINE.len())?;
        if !head.eq_ignore_ascii_case(LINE) {
            return None;
        }
        parse_prefixes(line[LINE.len()..].trim_start_matches("**"))
    })
}

/// The prefixes after one [`LINE`].
///
/// Prefixes are plain lowercase words (`[a-z][a-z0-9_-]*`), separated by
/// commas or spaces and possibly in backticks. The list ends at the first
/// other word, so a note after it, such as `(Release Please reads them)` or
/// `- see CONTRIBUTING`, is not read as prefixes. When that note itself
/// holds a comma, as in `conventional commits (feat, fix)`, the list is
/// ambiguous and the line records no convention: a convention the hub
/// misreads would refuse titles the owner meant to allow.
fn parse_prefixes(rest: &str) -> Option<Convention> {
    let mut prefixes: Vec<String> = Vec::new();
    for word in rest.split([',', ' ', '\t']) {
        let plain = word.trim_matches(['`', '*', '.']);
        if plain.is_empty() {
            continue;
        }
        if !is_prefix(plain) {
            // `word` is a slice of `rest`, so this is where the note starts.
            let note = &rest[word.as_ptr() as usize - rest.as_ptr() as usize..];
            if note.contains(',') {
                return None;
            }
            break;
        }
        if !prefixes.iter().any(|known| known == plain) {
            prefixes.push(plain.to_owned());
        }
    }
    (!prefixes.is_empty()).then_some(Convention { prefixes })
}

/// Whether `word` is a plain lowercase word a title can start with.
fn is_prefix(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_lowercase())
        && word
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

impl Convention {
    /// Whether `title` is `<prefix>[(scope)][!]: <summary>` with one of the
    /// prefixes, exactly as written, a non-empty scope without parentheses
    /// and a non-empty summary.
    pub(crate) fn matches(&self, title: &str) -> bool {
        let Some((head, summary)) = title.trim().split_once(':') else {
            return false;
        };
        if !summary.starts_with(' ') || summary.trim().is_empty() {
            return false;
        }
        let head = head.strip_suffix('!').unwrap_or(head);
        let prefix = match head.strip_suffix(')') {
            Some(scoped) => {
                let Some((prefix, scope)) = scoped.split_once('(') else {
                    return false;
                };
                if scope.trim().is_empty() || scope.contains(['(', ')']) {
                    return false;
                }
                prefix
            }
            None => head,
        };
        self.prefixes.iter().any(|known| known == prefix)
    }

    /// The form a title must take, for instructions and refusals.
    pub(crate) fn form(&self) -> String {
        format!(
            "\"<prefix>[(scope)][!]: <summary>\", where <prefix> is one of {} \
             (for example \"{}(hub): refuse a stale head\")",
            self.prefixes.join(", "),
            self.prefixes[0]
        )
    }

    /// The line a task run that may open pull requests is given.
    pub(crate) fn prompt_line(&self) -> String {
        format!(
            "Pull request titles in this project follow its convention ({LINE} in \
             project/instructions.md): {}. open_pull_request, edit_pull_request and mark_ready \
             refuse a task's pull request titled otherwise.",
            self.form()
        )
    }
}

/// The convention the project's instructions record, if any.
pub(crate) async fn project_convention(
    db: &HubDb,
    project: ProjectId,
) -> StoreResult<Option<Convention>> {
    let path = format!("projects/{}/instructions.md", project.get());
    Ok(db
        .read(&path)
        .await?
        .and_then(|file| convention(&file.content)))
}

/// Refuses a task's call that would open, retitle or ready a pull request
/// from a task branch whose title does not follow the project's convention.
///
/// `open_pull_request` always opens from the task's own branch, so its title
/// is checked as given. For `edit_pull_request` and `mark_ready` the pull
/// request is read from GitHub, and only one whose head is a task branch is
/// checked; when the hub cannot read it the call goes on as before, so a
/// convention never blocks a call it cannot judge. Lead calls, and every
/// call in a project with no convention, are not checked.
pub(crate) async fn check(
    db: &HubDb,
    github: Option<&dyn GithubSource>,
    lane: &Lane,
    tool: &str,
    arguments: &Json,
) -> Result<(), ToolError> {
    if lane.task_id.is_none() || !matches!(tool, OPEN_PULL_REQUEST | EDIT_PULL_REQUEST | MARK_READY)
    {
        return Ok(());
    }
    // The cheap refusals first, so a call the convention cannot fail reads
    // neither the instructions nor GitHub.
    let title = arguments["title"].as_str();
    if matches!(tool, OPEN_PULL_REQUEST | EDIT_PULL_REQUEST) && title.is_none() {
        return Ok(());
    }
    let Some(convention) = project_convention(db, lane.project_id)
        .await
        .map_err(tool_error)?
    else {
        return Ok(());
    };
    match tool {
        OPEN_PULL_REQUEST => match title {
            Some(title) if !convention.matches(title) => Err(ToolError::InvalidArguments(format!(
                "title {:?} does not follow this project's pull request title convention \
                 ({LINE} in project/instructions.md): {}. Call open_pull_request again with a \
                 title in that form.",
                title.trim(),
                convention.form()
            ))),
            _ => Ok(()),
        },
        EDIT_PULL_REQUEST => {
            let Some(title) = title.filter(|title| !convention.matches(title)) else {
                return Ok(());
            };
            let Some(number) = arguments["number"].as_u64() else {
                return Ok(());
            };
            match pull_request(db, github, lane, arguments, number).await? {
                Some((head, _)) if branch_task(&head).is_some() => {
                    Err(ToolError::InvalidArguments(format!(
                        "title {:?} does not follow this project's pull request title convention \
                         ({LINE} in project/instructions.md): {}. Call edit_pull_request again \
                         with a title in that form.",
                        title.trim(),
                        convention.form()
                    )))
                }
                _ => Ok(()),
            }
        }
        _ => {
            // A malformed batch is refused by the same parser that performs
            // it, before any pull request is read from GitHub.
            let numbers: Vec<u64> = match arguments.get("numbers") {
                Some(numbers) => crate::publish::ready_batch(numbers)?
                    .into_iter()
                    .map(std::num::NonZeroU64::get)
                    .collect(),
                None => arguments["number"].as_u64().into_iter().collect(),
            };
            let mut off = Vec::new();
            for number in numbers {
                if let Some((head, title)) =
                    pull_request(db, github, lane, arguments, number).await?
                    && branch_task(&head).is_some()
                    && !convention.matches(&title)
                {
                    off.push(format!("#{number} is titled {title:?}"));
                }
            }
            if off.is_empty() {
                return Ok(());
            }
            Err(ToolError::InvalidArguments(format!(
                "{}, which does not follow this project's pull request title convention ({LINE} \
                 in project/instructions.md): {}. Retitle it with edit_pull_request, then call \
                 mark_ready again.",
                off.join(", "),
                convention.form()
            )))
        }
    }
}

/// The head branch and title of pull request `number` of the call's
/// registered GitHub repository, or `None` when the hub cannot read it.
async fn pull_request(
    db: &HubDb,
    github: Option<&dyn GithubSource>,
    lane: &Lane,
    arguments: &Json,
    number: u64,
) -> Result<Option<(String, String)>, ToolError> {
    let Some(github) = github else {
        return Ok(None);
    };
    // An unregistered repository is refused later with a better message.
    let Ok((_, full_name)) = crate::publish::registered_github(db, lane, arguments).await else {
        return Ok(None);
    };
    let Ok(Some(pull)) = github
        .read(&format!("repos/{full_name}/pulls/{number}"))
        .await
    else {
        return Ok(None);
    };
    Ok(pull["head"]["ref"]
        .as_str()
        .zip(pull["title"].as_str())
        .map(|(head, title)| (head.to_owned(), title.to_owned())))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONVENTIONAL: &str =
        "PR title prefixes: feat, fix, chore, docs, refactor, perf, test, ci, build";

    #[test]
    fn the_convention_is_the_first_prefixes_line_that_names_one() {
        assert_eq!(convention(""), None);
        assert_eq!(convention("# Owner decisions\n- Keep it short."), None);
        let found = convention(&format!("# Rules\n\n{CONVENTIONAL}\n")).unwrap();
        assert_eq!(
            found.prefixes,
            [
                "feat", "fix", "chore", "docs", "refactor", "perf", "test", "ci", "build"
            ]
        );
        for line in [
            "- pr title prefixes: `feat`, `fix`.",
            "* **PR title prefixes:** feat fix",
            "  + PR TITLE PREFIXES: feat,fix, feat",
        ] {
            assert_eq!(
                convention(line).map(|found| found.prefixes),
                Some(vec!["feat".to_owned(), "fix".to_owned()]),
                "{line}"
            );
        }
        assert_eq!(convention("PR title prefixes:"), None, "no prefix named");
        assert_eq!(convention("PR title prefixes: (none)"), None);
        assert_eq!(convention("PR title prefixes: - feat"), None, "a bare dash");
        assert_eq!(
            convention("PR title prefixes: Feat, fix"),
            None,
            "not lowercase"
        );
        assert_eq!(
            convention("PR title prefixes: feat\nPR title prefixes: fix")
                .map(|found| found.prefixes),
            Some(vec!["feat".to_owned()]),
            "the first line wins"
        );
        assert_eq!(
            convention(
                "PR title prefixes: conventional commits (feat, fix)\nPR title prefixes: feat, fix"
            )
            .map(|found| found.prefixes),
            Some(vec!["feat".to_owned(), "fix".to_owned()]),
            "a line that records nothing does not hide a later one"
        );
        assert_eq!(
            convention("PR title prefixes: (none)\n- PR title prefixes: chore")
                .map(|found| found.prefixes),
            Some(vec!["chore".to_owned()]),
            "nor does a line that names no prefix"
        );
        assert_eq!(
            convention("Our PR title prefixes: feat"),
            None,
            "only a line that starts with it"
        );
    }

    /// The three lines of the review of #1002: a note after the list is not
    /// read as prefixes, and a list the hub cannot tell from its note
    /// records nothing.
    #[test]
    fn a_note_after_the_prefixes_is_not_a_prefix() {
        let prefixes = |line: &str| convention(line).map(|found| found.prefixes);
        let words = |words: &[&str]| Some(words.iter().map(|w| (*w).to_owned()).collect());
        assert_eq!(
            prefixes("PR title prefixes: feat, fix, chore, docs (Release Please reads them)"),
            words(&["feat", "fix", "chore", "docs"])
        );
        assert_eq!(
            prefixes("PR title prefixes: conventional commits (feat, fix, chore)"),
            None
        );
        assert_eq!(
            prefixes("PR title prefixes: feat, fix, chore - see CONTRIBUTING"),
            words(&["feat", "fix", "chore"])
        );
        assert_eq!(
            prefixes("PR title prefixes: `feat`, `fix`. Release Please reads them."),
            words(&["feat", "fix"]),
            "a capitalised word ends the list"
        );
    }

    #[test]
    fn a_title_needs_a_known_prefix_an_optional_scope_and_a_summary() {
        let convention = convention(CONVENTIONAL).unwrap();
        for good in [
            "feat: add the page",
            "fix(hub): refuse a stale head",
            "feat(desktop)!: drop the old screen",
            "chore!: bump the minimum toolchain",
            "chore(main): release 1.4.0",
            "  docs: explain the convention  ",
            "fix(hub,store): keep both",
        ] {
            assert!(convention.matches(good), "{good}");
        }
        for bad in [
            "Add the page",
            "feat add the page",
            "feat:add the page",
            "feat: ",
            "Feat: add the page",
            "feature: add the page",
            "feat(): add the page",
            "feat(a(b)): add the page",
            "feat (hub): add the page",
            "wip: add the page",
            ": add the page",
        ] {
            assert!(!convention.matches(bad), "{bad}");
        }
    }

    #[test]
    fn the_form_names_every_prefix_with_an_example() {
        let convention = convention("PR title prefixes: fix, feat").unwrap();
        let form = convention.form();
        assert!(form.contains("one of fix, feat"), "{form}");
        assert!(form.contains("\"fix(hub): refuse a stale head\""), "{form}");
        assert!(convention.prompt_line().contains("open_pull_request"));
    }
}
