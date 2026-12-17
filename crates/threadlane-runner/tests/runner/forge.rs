//! [`GitForge`] in a task's worktree (docs/milestone-3.md §1 item 4): its
//! push with real `git` against a local bare repository, its pull requests
//! against a fake `gh` that records how it was started. No network.

#![cfg(unix)]

use std::path::{Path, PathBuf};

use tempfile::TempDir;
use threadlane_core::forge::{ApprovedBranch, Forge};
use threadlane_core::ids::{ProjectId, RepositoryId, TaskId};
use threadlane_core::model::Repository;
use threadlane_core::workspace::{Workspaces, task_branch};
use threadlane_runner::{GitForge, GitWorkspaces};
use threadlane_testkit::git::{bare_repository, git};
use threadlane_testkit::script::write_executable;

const TASK: TaskId = TaskId(1);

/// A task's worktree of `app`, with one commit of work on its branch, and
/// the bare repository it was cloned from.
async fn worktree_with_work(dir: &Path) -> (PathBuf, PathBuf) {
    let remote = bare_repository(&dir.join("remotes"), "app");
    let repository = Repository {
        id: RepositoryId(1),
        project_id: ProjectId(1),
        name: "app".into(),
        remote_url: remote.display().to_string(),
        default_branch: "main".into(),
        protected_branches: Vec::new(),
    };
    let workspaces = GitWorkspaces::new(dir.join("workspaces"));
    let worktree = workspaces
        .prepare(TASK, std::slice::from_ref(&repository))
        .await
        .unwrap()
        .remove(0);
    std::fs::write(worktree.join("page.html"), "<h1>Page</h1>\n").unwrap();
    workspaces
        .checkpoint(TASK, &[repository], "Add the page")
        .await
        .unwrap();
    (worktree, remote)
}

#[tokio::test]
async fn push_publishes_the_task_branch_to_the_remote_and_is_safe_to_repeat() {
    let dir = tempfile::tempdir().unwrap();
    let (worktree, remote) = worktree_with_work(dir.path()).await;
    let branch = task_branch(TASK);
    let forge = GitForge::default();
    let revision = git(&worktree, &["rev-parse", "HEAD"]);
    let approved = ApprovedBranch {
        name: &branch,
        revision: revision.trim(),
    };
    forge.push(&worktree, approved).await.unwrap();
    forge.push(&worktree, approved).await.unwrap();
    assert_eq!(
        git(&remote, &["rev-parse", &branch]),
        git(&worktree, &["rev-parse", "HEAD"]),
        "the remote has the task's work"
    );
    assert_eq!(
        git(&remote, &["rev-parse", "main"]),
        git(&worktree, &["rev-parse", "HEAD~1"]),
        "and nothing else moved"
    );
}

#[tokio::test]
async fn push_uses_the_approved_commit_even_if_the_local_ref_moves() {
    let dir = tempfile::tempdir().unwrap();
    let (worktree, remote) = worktree_with_work(dir.path()).await;
    let branch = task_branch(TASK);
    let revision = git(&worktree, &["rev-parse", "HEAD"]);
    git(
        &worktree,
        &["commit", "--allow-empty", "-m", "Later checkpoint"],
    );
    GitForge::default()
        .push(
            &worktree,
            ApprovedBranch {
                name: &branch,
                revision: revision.trim(),
            },
        )
        .await
        .unwrap();
    assert_eq!(git(&remote, &["rev-parse", &branch]), revision);
    assert_ne!(git(&worktree, &["rev-parse", &branch]), revision);
}

/// A fake `gh` that appends its arguments, NUL-separated and ended by a
/// line `<<end>>`, and its working directory to files in its own directory,
/// and prints a pull request URL for `pr create` and for `pr list` once one
/// was created. `api user` prints the login `me`, or fails if `login` is
/// false.
struct FakeGh {
    dir: TempDir,
}

impl FakeGh {
    fn new() -> Self {
        Self::with_login(true)
    }

    fn with_login(login: bool) -> Self {
        let api_user = if login {
            "echo me"
        } else {
            "echo 'HTTP 401' >&2; exit 1"
        };
        let dir = tempfile::tempdir().unwrap();
        let record = dir.path().display().to_string();
        let script = format!(
            "#!/bin/sh\n\
             printf '%s\\0' \"$@\" >> {record}/args\n\
             printf '<<end>>\\n' >> {record}/args\n\
             pwd -P >> {record}/cwd\n\
             if [ \"$1 $2\" = \"pr create\" ]; then\n\
               touch {record}/created\n\
               echo 'Creating draft pull request for threadlane/T-0001 into main'\n\
               echo 'https://github.test/me/app/pull/7'\n\
             elif [ \"$1 $2\" = \"pr list\" ] && [ -f {record}/downstack ]; then\n\
               cat {record}/downstack\n\
             elif [ \"$1 $2\" = \"pr list\" ] && [ -f {record}/created ]; then\n\
               echo 'https://github.test/me/app/pull/7'\n\
             elif [ \"$1 $2 $4\" = \"pr view --json=isDraft,headRefOid\" ] && [ -f {record}/draft_unreadable ]; then\n\
               echo 'gh: timed out' >&2; exit 1\n\
             elif [ \"$1 $2 $4\" = \"pr view --json=isDraft,headRefOid\" ]; then\n\
               cat {record}/draft-$3 2>/dev/null || echo false\n\
             elif [ \"$1 $2\" = \"pr merge\" ] && [ -f {record}/merge_fails-$3 ]; then\n\
               echo 'Head branch was modified. Review and try the merge again. (HTTP 409)' >&2; exit 1\n\
             elif [ \"$1 $2\" = \"pr ready\" ] && [ -f {record}/ready_fails ]; then\n\
               echo 'GraphQL: Resource not accessible by integration (HTTP 403)' >&2; exit 1\n\
             elif [ \"$1 $3\" = \"pr 18\" ]; then\n\
               touch {record}/wrote_18; sleep 5\n\
             elif [ \"$3\" = \"--method=PUT\" ] && [ -f {record}/put_hangs ]; then\n\
               touch {record}/wrote_put; sleep 5\n\
             elif [ \"$1 $2 $3\" = \"pr merge 13\" ]; then\n\
               echo 'Head branch was modified. Review and try the merge again. (HTTP 409)' >&2; exit 1\n\
             elif [ \"$1 $2 $3\" = \"pr ready 13\" ]; then\n\
               echo 'GraphQL: Could not resolve to a PullRequest (HTTP 404)' >&2; exit 1\n\
             elif [ \"$1 $2 $3\" = \"pr merge 17\" ]; then\n\
               echo 'GraphQL: This pull request is part of a stack and must be merged using the asynchronous merge REST API (mergePullRequest)' >&2; exit 1\n\
             elif [ \"$1 $2 $4\" = \"pr view --json=state\" ] && [ -f {record}/state_fails ]; then\n\
               echo 'gh: timed out' >&2; exit 1\n\
             elif [ \"$1 $2 $3\" = \"pr view 15\" ]; then\n\
               echo OPEN\n\
             elif [ \"$1 $2\" = \"pr view\" ]; then\n\
               echo MERGED\n\
             elif [ \"$3\" = \"--paginate\" ] && [ -f {record}/reviews ]; then\n\
               cat {record}/reviews\n\
             elif [ \"$3\" = \"--method=GET\" ] && echo \"$4\" | grep -q /git/commits/; then\n\
               cat {record}/commit.json 2>/dev/null || {{ echo 'gh: Not Found (HTTP 404)' >&2; exit 1; }}\n\
             elif [ \"$3 $4\" = \"--method=POST repos/acme/app/git/refs\" ] && [ -f {record}/refs_error ]; then\n\
               cat {record}/refs_error >&2; exit 1\n\
             elif [ \"$3\" = \"--method=GET\" ] && echo \"$4\" | grep -q /git/ref/; then\n\
               cat {record}/ref.json 2>/dev/null || {{ echo 'gh: Not Found (HTTP 404)' >&2; exit 1; }}\n\
             elif [ \"$3\" = \"--method=GET\" ] && echo \"$4\" | grep -q /compare/; then\n\
               cat {record}/compare.json\n\
             elif [ \"$3\" = graphql ] && [ -f \"{record}/mutation_hangs-${{7#id=}}\" ] && [ \"${{5#query=mutation}}\" != \"$5\" ]; then\n\
               touch \"{record}/wrote_mutation-${{7#id=}}\"; sleep 5\n\
             elif [ \"$3\" = graphql ] && [ -f \"{record}/thread-${{7#id=}}.json\" ]; then\n\
               cat \"{record}/thread-${{7#id=}}.json\"\n\
             elif [ \"$3\" = graphql ] && [ -f {record}/thread.json ]; then\n\
               cat {record}/thread.json\n\
             elif [ \"$3\" = \"--method=GET\" ] && echo \"$4\" | grep -q /pulls/; then\n\
               n=$(cat {record}/polls 2>/dev/null || echo 0); echo $((n + 1)) > {record}/polls\n\
               if [ \"$n\" -lt \"$(cat {record}/pending_polls 2>/dev/null || echo 0)\" ]; then\n\
                 echo '{{\"status\":\"pending\",\"details\":{{\"uuid\":\"u1\"}}}}'\n\
               else cat {record}/pull.json; fi\n\
             elif [ \"$1 $2\" = \"api user\" ]; then\n\
               {api_user}\n\
             elif [ \"$1\" = api ]; then\n\
               for last; do :; done\n\
               case \"$3 $last\" in\n\
                 '--method=GET repos/acme/app/issues/12') echo '{{\"number\":12}}' ;;\n\
                 '--method=GET repos/acme/app/issues/13') echo '{{\"pull_request\":{{}}}}' ;;\n\
                 '--method=GET repos/acme/app/labels') printf 'bug\\nNeeds Review\\n' ;;\n\
                 '--method=GET repos/acme/app') cat {record}/repo.json 2>/dev/null ;;\n\
                 '--method=PUT repos/acme/app/pulls/17/merge-async') echo '{{\"status\":\"pending\",\"details\":{{\"uuid\":\"u1\",\"message\":\"queued\"}}}}' ;;\n\
                 '--method=DELETE repos/acme/app/issues/12/labels/gone') echo 'Not Found (HTTP 404)' >&2; exit 1 ;;\n\
               esac\n\
             fi\n"
        );
        let program = dir.path().join("gh");
        write_executable(&program, &script);
        Self { dir }
    }

    fn program(&self) -> PathBuf {
        self.dir.path().join("gh")
    }

    /// The arguments of each invocation, in order.
    fn invocations(&self) -> Vec<Vec<String>> {
        let recorded = std::fs::read_to_string(self.dir.path().join("args")).unwrap_or_default();
        recorded
            .split("<<end>>\n")
            .filter(|call| !call.is_empty())
            .map(|call| {
                call.trim_end_matches('\0')
                    .split('\0')
                    .map(str::to_owned)
                    .collect()
            })
            .collect()
    }

    /// The invocations other than the draft reads before each merge (#978).
    fn without_draft_reads(&self) -> Vec<Vec<String>> {
        self.invocations()
            .into_iter()
            .filter(|call| !call.iter().any(|arg| arg == "--json=isDraft,headRefOid"))
            .collect()
    }

    fn working_dirs(&self) -> Vec<PathBuf> {
        std::fs::read_to_string(self.dir.path().join("cwd"))
            .unwrap_or_default()
            .lines()
            .map(PathBuf::from)
            .collect()
    }
}

#[tokio::test]
async fn a_draft_pull_request_is_opened_with_exact_arguments_after_the_push() {
    let dir = tempfile::tempdir().unwrap();
    let (worktree, remote) = worktree_with_work(dir.path()).await;
    let gh = FakeGh::new();
    let forge = GitForge::with_gh(gh.program());
    let branch = task_branch(TASK);
    let revision = git(&worktree, &["rev-parse", "HEAD"]);

    assert_eq!(forge.find_pull_request(&worktree, &branch).await, Ok(None));
    let url = forge
        .open_draft_pull_request(
            &worktree,
            ApprovedBranch {
                name: &branch,
                revision: revision.trim(),
            },
            "main",
            "--title=hijack",
            "Adds the page.\n\n- one\n- two\n",
            "Engineer, T-0001",
        )
        .await
        .unwrap();
    assert_eq!(url, "https://github.test/me/app/pull/7");
    assert_eq!(
        forge.find_pull_request(&worktree, &branch).await,
        Ok(Some(url))
    );

    let list = [
        "pr",
        "list",
        "--head",
        "threadlane/T-0001",
        "--state",
        "all",
        "--limit",
        "1",
        "--json",
        "url",
        "--jq",
        ".[].url",
    ];
    assert_eq!(
        gh.invocations(),
        vec![
            list.map(str::to_owned).to_vec(),
            ["api", "user", "--jq", ".login"]
                .map(str::to_owned)
                .to_vec(),
            [
                "pr",
                "create",
                "--draft",
                "--head",
                "threadlane/T-0001",
                "--base",
                "main",
                // Bound to their option, so a title cannot pass as one.
                "--title=--title=hijack",
                "--body=Adds the page.\n\n- one\n- two\n\n\
                 🤖 Opened by Threadlane (Engineer, T-0001) acting for @me",
            ]
            .map(str::to_owned)
            .to_vec(),
            list.map(str::to_owned).to_vec(),
        ]
    );
    let worktree = worktree.canonicalize().unwrap();
    assert!(
        gh.working_dirs().iter().all(|cwd| *cwd == worktree),
        "gh runs in the task's worktree: {:?}",
        gh.working_dirs()
    );
    assert_eq!(
        git(&remote, &["rev-parse", &branch]),
        git(&worktree, &["rev-parse", "HEAD"]),
        "opening a pull request publishes its branch first"
    );
}

#[tokio::test]
async fn a_failed_login_lookup_keeps_the_agent_attribution_and_is_not_repeated() {
    let dir = tempfile::tempdir().unwrap();
    let (worktree, _remote) = worktree_with_work(dir.path()).await;
    let gh = FakeGh::with_login(false);
    let forge = GitForge::with_gh(gh.program());
    let branch = task_branch(TASK);
    let revision = git(&worktree, &["rev-parse", "HEAD"]);
    let approved = ApprovedBranch {
        name: &branch,
        revision: revision.trim(),
    };
    for _ in 0..2 {
        let url = forge
            .open_draft_pull_request(&worktree, approved, "main", "t", "Body", "Engineer, T-0001")
            .await
            .unwrap();
        assert_eq!(url, "https://github.test/me/app/pull/7");
    }
    let calls = gh.invocations();
    let lookups = calls.iter().filter(|call| call[0] == "api").count();
    assert_eq!(lookups, 1, "the login is looked up once: {calls:?}");
    let bodies: Vec<_> = calls
        .iter()
        .filter_map(|call| call.last())
        .filter(|arg| arg.starts_with("--body="))
        .collect();
    assert_eq!(
        bodies,
        ["--body=Body\n\n🤖 Opened by Threadlane (Engineer, T-0001)"; 2]
    );
}

#[tokio::test]
async fn a_retried_review_is_published_once_on_its_commit() {
    let gh = FakeGh::new();
    let forge = GitForge::with_gh(gh.program());
    let marker = "<!-- threadlane-review-test -->";
    let body = "Feedback\n\n🤖 Reviewed by Threadlane (Reviewer, T-0001)";
    for _ in 0..2 {
        forge
            .publish_review("https://github.test/me/app/pull/7", "abcd", body, "test")
            .await
            .unwrap();
        std::fs::write(gh.dir.path().join("reviews"), marker).unwrap();
    }
    let calls = gh.invocations();
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[0], calls[2]);
    assert_eq!(
        calls[1],
        [
            "api",
            "--hostname=github.test",
            "--method",
            "POST",
            "repos/me/app/pulls/7/reviews",
            "-f",
            "event=COMMENT",
            "-f",
            "commit_id=abcd",
            "-f",
            &format!("body={body}\n\n{marker}")
        ]
    );
}

/// A fake `gh` whose `auth status` prints token-like lines and exits with
/// `code`, recording its arguments.
fn gh_auth(code: u8) -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("gh");
    let script = format!(
        "#!/bin/sh\nprintf '%s ' \"$@\" >> {}/args\n\
         echo '  - Token: gho_************************************'\n\
         exit {code}\n",
        dir.path().display()
    );
    write_executable(&program, &script);
    (dir, program)
}

#[tokio::test]
async fn the_gh_login_is_read_from_the_exit_status_of_gh_auth_status_alone() {
    let (dir, program) = gh_auth(0);
    assert!(GitForge::with_gh(&program).logged_in().await);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("args")).unwrap(),
        "auth status "
    );
    let (_dir, program) = gh_auth(1);
    assert!(!GitForge::with_gh(program).logged_in().await);
    assert!(
        !GitForge::with_gh("/nonexistent/gh").logged_in().await,
        "no gh is no login"
    );
}

#[tokio::test]
async fn repository_actions_use_the_registered_remote_and_bind_text_to_flags() {
    use threadlane_core::forge::{CommentTarget, RepositoryAction};
    let gh = FakeGh::new();
    let forge = GitForge::with_gh(gh.program());
    let number = std::num::NonZeroU64::new(12).unwrap();
    let remote = "git@github.test:ACME/APP.git";
    for target in [CommentTarget::Issue, CommentTarget::PullRequest] {
        forge
            .apply(
                remote,
                &RepositoryAction::Comment {
                    target,
                    number,
                    body: "--help".into(),
                },
            )
            .await
            .unwrap();
    }
    forge
        .apply(
            remote,
            &RepositoryAction::CreateIssue {
                title: "Title".into(),
                body: "First line\nNext".into(),
            },
        )
        .await
        .unwrap();
    forge
        .apply(
            remote,
            &RepositoryAction::Merge {
                number,
                expected_head: "a".repeat(40),
                method: Some(threadlane_core::forge::MergeMethod::Merge),
            },
        )
        .await
        .unwrap();
    forge
        .apply(remote, &RepositoryAction::MarkReady { number })
        .await
        .unwrap();
    for (title, body) in [
        (Some("New title"), Some("Head is now abc")),
        (None, Some("-x")),
    ] {
        forge
            .apply(
                remote,
                &RepositoryAction::EditPullRequest {
                    number,
                    title: title.map(str::to_owned),
                    body: body.map(str::to_owned),
                },
            )
            .await
            .unwrap();
    }
    forge
        .apply(
            remote,
            &RepositoryAction::GhCli {
                args: ["issue", "edit", "12", "--add-label=bug"]
                    .map(str::to_owned)
                    .to_vec(),
            },
        )
        .await
        .unwrap();
    forge
        .apply(
            remote,
            &RepositoryAction::GhCli {
                args: ["repo", "view", "--json", "name"]
                    .map(str::to_owned)
                    .to_vec(),
            },
        )
        .await
        .unwrap();
    forge
        .apply(remote, &RepositoryAction::AssignIssue { number })
        .await
        .unwrap();
    let repo = "--repo=github.test/acme/app";
    assert_eq!(
        gh.invocations(),
        [
            vec!["issue", "comment", "12", "--body=--help", repo],
            vec!["pr", "comment", "12", "--body=--help", repo],
            vec![
                "issue",
                "create",
                "--title=Title",
                "--body=First line\nNext",
                repo
            ],
            vec![
                "pr",
                "view",
                "12",
                "--json=isDraft,headRefOid",
                "--jq=\"\\(.isDraft) \\(.headRefOid)\"",
                repo
            ],
            vec![
                "pr",
                "merge",
                "12",
                "--merge",
                &format!("--match-head-commit={}", "a".repeat(40)),
                repo
            ],
            vec!["pr", "ready", "12", repo],
            vec![
                "pr",
                "edit",
                "12",
                "--title=New title",
                "--body=Head is now abc",
                repo
            ],
            vec!["pr", "edit", "12", "--body=-x", repo],
            vec!["issue", "edit", "12", "--add-label=bug", repo],
            vec!["repo", "view", "github.test/acme/app", "--json", "name"],
            vec!["issue", "edit", "12", "--add-assignee=@me", repo],
        ]
    );
}

#[tokio::test]
async fn issue_labels_use_gh_api_and_report_labels_the_repository_lacks() {
    use threadlane_core::forge::RepositoryAction;
    let gh = FakeGh::new();
    let forge = GitForge::with_gh(gh.program());
    let remote = "git@github.test:ACME/APP.git";
    let label = |number: u64| RepositoryAction::LabelIssue {
        number: std::num::NonZeroU64::new(number).unwrap(),
        add: vec!["needs review".into(), "bug".into(), "nope".into()],
        remove: vec!["gone".into(), "area: hub".into()],
    };
    let report = forge.apply(remote, &label(12)).await.unwrap();
    assert_eq!(
        report,
        "Issue #12 in github.test/acme/app: Added needs review, bug. Not added, because \
         github.test/acme/app has no such label: nope. Removed gone, area: hub."
    );
    let host = "--hostname=github.test";
    assert_eq!(
        gh.invocations(),
        [
            vec!["api", host, "--method=GET", "repos/acme/app/issues/12"],
            vec![
                "api",
                host,
                "--method=GET",
                "--paginate",
                "--jq=.[].name",
                "repos/acme/app/labels"
            ],
            vec![
                "api",
                host,
                "--method=POST",
                "--raw-field=labels[]=needs review",
                "--raw-field=labels[]=bug",
                "repos/acme/app/issues/12/labels"
            ],
            vec![
                "api",
                host,
                "--method=DELETE",
                "repos/acme/app/issues/12/labels/gone"
            ],
            vec![
                "api",
                host,
                "--method=DELETE",
                "repos/acme/app/issues/12/labels/area%3A%20hub"
            ],
        ],
        "labels the repository lacks are never sent, so none is created"
    );

    let gh = FakeGh::new();
    let forge = GitForge::with_gh(gh.program());
    let error = forge.apply(remote, &label(13)).await.unwrap_err();
    assert!(error.0.contains("is a pull request"), "{error}");
    assert_eq!(
        gh.invocations().len(),
        1,
        "nothing is changed on a pull request"
    );
}

#[tokio::test]
async fn a_branch_is_deleted_only_while_it_still_points_at_the_expected_head() {
    use threadlane_core::forge::RepositoryAction;
    let dir = tempfile::tempdir().unwrap();
    let bare = bare_repository(dir.path(), "app");
    let remote = "https://github.test/acme/app.git";
    // Real `git`, with the forge's remote rewritten to the local bare repository.
    let fake_git = dir.path().join("git");
    write_executable(
        &fake_git,
        &format!(
            "#!/bin/sh\nexec git -c url.{}.insteadOf={remote} \"$@\"\n",
            bare.display()
        ),
    );
    let head = git(&bare, &["rev-parse", "main"]).trim().to_owned();
    let moved = git(
        &bare,
        &["commit-tree", "main^{tree}", "-p", "main", "-m", "moved"],
    )
    .trim()
    .to_owned();
    let close = RepositoryAction::ClosePullRequest {
        number: 12.try_into().unwrap(),
        expected_head: head.clone(),
        delete_branch: true,
    };
    let gh = || {
        let gh = FakeGh::new();
        let pull = serde_json::json!({
            "state": "open",
            "base": {"ref": "main"},
            "head": {"sha": head, "ref": "dup/pr", "repo": {"full_name": "acme/app", "default_branch": "main"}}
        });
        std::fs::write(gh.dir.path().join("pull.json"), pull.to_string()).unwrap();
        // GitHub's view of the branch, read before the push.
        let live = serde_json::json!({"object": {"sha": head}});
        std::fs::write(gh.dir.path().join("ref.json"), live.to_string()).unwrap();
        gh
    };

    // Still at the expected head: closed, then deleted.
    git(&bare, &["update-ref", "refs/heads/dup/pr", &head]);
    let fake_gh = gh();
    let forge = GitForge::with_gh(fake_gh.program()).with_git(&fake_git);
    let done = forge.apply(remote, &close).await.unwrap();
    assert!(done.contains("and deleted its branch dup/pr"), "{done}");
    assert_eq!(git(&bare, &["branch", "--list", "dup/pr"]), "");
    assert!(
        !fake_gh
            .invocations()
            .iter()
            .any(|argv| argv.contains(&"--method=DELETE".into())),
        "the branch is deleted by the leased push, not the API"
    );

    // Pushed to after the check: the lease keeps the push, and the close is still reported.
    git(&bare, &["update-ref", "refs/heads/dup/pr", &moved]);
    let fake_gh = gh();
    let forge = GitForge::with_gh(fake_gh.program()).with_git(&fake_git);
    let done = forge.apply(remote, &close).await.unwrap();
    assert!(done.starts_with("Closed pull request #12"), "{done}");
    assert!(done.contains("Warning: kept branch dup/pr"), "{done}");
    assert_eq!(git(&bare, &["rev-parse", "dup/pr"]).trim(), moved);
}

#[tokio::test]
async fn a_close_is_refused_once_the_head_moved_and_deletes_only_a_same_repository_branch() {
    use threadlane_core::forge::RepositoryAction;
    let head = "0123456789abcdef0123456789abcdef01234567";
    let close = |delete_branch| RepositoryAction::ClosePullRequest {
        number: 12.try_into().unwrap(),
        expected_head: head.into(),
        delete_branch,
    };
    let pull = |sha: &str, state: &str, owner: &str, branch: &str| {
        serde_json::json!({
            "state": state,
            "base": {"ref": "main"},
            "head": {"sha": sha, "ref": branch, "repo": {"full_name": format!("{owner}/app"), "default_branch": "main"}}
        })
        .to_string()
    };
    let remote = "https://github.test/acme/app.git";
    let get = vec![
        "api",
        "--hostname=github.test",
        "--method=GET",
        "repos/acme/app/pulls/12",
    ];
    let patch = vec![
        "api",
        "--hostname=github.test",
        "--method=PATCH",
        "repos/acme/app/pulls/12",
        "-f",
        "state=closed",
    ];
    let get_ref = vec![
        "api",
        "--hostname=github.test",
        "--method=GET",
        "repos/acme/app/git/ref/heads/dup/pr",
    ];

    // The head moved since it was shown: nothing is changed.
    let gh = FakeGh::new();
    let moved = "1123456789abcdef0123456789abcdef01234567";
    std::fs::write(
        gh.dir.path().join("pull.json"),
        pull(moved, "open", "Acme", "dup/pr"),
    )
    .unwrap();
    let forge = GitForge::with_gh(gh.program());
    let error = forge.apply(remote, &close(true)).await.unwrap_err();
    assert!(error.0.contains("no longer has expected head"), "{error}");
    assert_eq!(gh.invocations(), std::slice::from_ref(&get));

    let ref_json = |sha: &str| serde_json::json!({"object": {"sha": sha}}).to_string();

    // A reused branch whose ref moved past the closed PR's frozen head is kept.
    let gh = FakeGh::new();
    std::fs::write(
        gh.dir.path().join("pull.json"),
        pull(head, "closed", "acme", "dup/pr"),
    )
    .unwrap();
    std::fs::write(gh.dir.path().join("ref.json"), ref_json(moved)).unwrap();
    let forge = GitForge::with_gh(gh.program());
    let done = forge.apply(remote, &close(true)).await.unwrap();
    assert!(done.contains("Warning: kept branch dup/pr"), "{done}");
    assert_eq!(gh.invocations(), [get.clone(), get_ref.clone()]);

    // A branch already gone (404) counts as deleted.
    let gh = FakeGh::new();
    std::fs::write(
        gh.dir.path().join("pull.json"),
        pull(head, "open", "acme", "dup/pr"),
    )
    .unwrap();
    let forge = GitForge::with_gh(gh.program());
    let done = forge.apply(remote, &close(true)).await.unwrap();
    assert!(done.contains("already deleted"), "{done}");
    assert_eq!(gh.invocations(), [get.clone(), patch, get_ref]);

    // A merged PR is reported as merged; a null head repository means its branch is gone.
    let gh = FakeGh::new();
    std::fs::write(
        gh.dir.path().join("pull.json"),
        serde_json::json!({
            "state": "closed",
            "merged": true,
            "base": {"ref": "main"},
            "head": {"sha": head, "ref": "dup/pr", "repo": null}
        })
        .to_string(),
    )
    .unwrap();
    let forge = GitForge::with_gh(gh.program());
    let done = forge.apply(remote, &close(true)).await.unwrap();
    assert!(done.contains("already merged"), "{done}");
    assert_eq!(gh.invocations(), std::slice::from_ref(&get));

    // Already closed, as on a retry, and the branch kept.
    let gh = FakeGh::new();
    std::fs::write(
        gh.dir.path().join("pull.json"),
        pull(head, "closed", "acme", "dup/pr"),
    )
    .unwrap();
    let forge = GitForge::with_gh(gh.program());
    forge.apply(remote, &close(false)).await.unwrap();
    assert_eq!(gh.invocations(), std::slice::from_ref(&get));

    // A fork's branch, or the base branch, is never deleted.
    for (owner, branch) in [("fork", "dup/pr"), ("acme", "main")] {
        let gh = FakeGh::new();
        std::fs::write(
            gh.dir.path().join("pull.json"),
            pull(head, "open", owner, branch),
        )
        .unwrap();
        let forge = GitForge::with_gh(gh.program());
        assert!(
            forge.apply(remote, &close(true)).await.is_err(),
            "{owner} {branch}"
        );
        assert_eq!(gh.invocations(), std::slice::from_ref(&get));
    }
}

const PR_HEAD: &str = "0123456789abcdef0123456789abcdef01234567";
const OLD_HEAD: &str = "1123456789abcdef0123456789abcdef01234567";

/// A fake `gh` whose PR #12 has head `head`.
fn gh_at(head: &str) -> FakeGh {
    let gh = FakeGh::new();
    let pull = serde_json::json!({"state": "open", "head": {"sha": head}});
    std::fs::write(gh.dir.path().join("pull.json"), pull.to_string()).unwrap();
    gh
}

fn get_pull() -> Vec<String> {
    [
        "api",
        "--hostname=github.test",
        "--method=GET",
        "repos/acme/app/pulls/12",
    ]
    .map(str::to_owned)
    .to_vec()
}

#[tokio::test]
async fn a_review_thread_is_resolved_only_at_the_approved_head_on_its_own_pull_request() {
    use threadlane_core::forge::RepositoryAction;
    let remote = "https://github.test/acme/app.git";
    let fixed_by = "2223456789abcdef0123456789abcdef01234567";
    let resolve = RepositoryAction::ResolveReviewThread {
        number: 12.try_into().unwrap(),
        expected_head: PR_HEAD.into(),
        thread_id: "PRRT_kw1".into(),
        fixed_by: Some(fixed_by.into()),
        body: "Guarded the null case.".into(),
    };
    let thread = |number: u64, owner: &str, resolved: bool| {
        serde_json::json!({"data": {"node": {"isResolved": resolved,
            "pullRequest": {"number": number, "repository": {"nameWithOwner": format!("{owner}/app")}}}}})
        .to_string()
    };
    let setup = |head: &str, status: &str, thread: String| {
        let gh = gh_at(head);
        let compare = serde_json::json!({"status": status}).to_string();
        std::fs::write(gh.dir.path().join("compare.json"), compare).unwrap();
        std::fs::write(gh.dir.path().join("thread.json"), thread).unwrap();
        gh
    };

    // The head moved past the approval: nothing else is asked or changed.
    let gh = setup(OLD_HEAD, "ahead", thread(12, "acme", false));
    let error = GitForge::with_gh(gh.program())
        .apply(remote, &resolve)
        .await
        .unwrap_err();
    assert!(error.0.contains("no longer has expected head"), "{error}");
    assert_eq!(gh.invocations(), [get_pull()]);

    // The head does not contain the fixing commit.
    let gh = setup(PR_HEAD, "diverged", thread(12, "acme", false));
    let error = GitForge::with_gh(gh.program())
        .apply(remote, &resolve)
        .await
        .unwrap_err();
    assert!(error.0.contains("does not contain"), "{error}");
    assert_eq!(gh.invocations().len(), 2);

    // A thread of another pull request or repository is refused.
    for other in [thread(13, "acme", false), thread(12, "evil", false)] {
        let gh = setup(PR_HEAD, "ahead", other);
        let error = GitForge::with_gh(gh.program())
            .apply(remote, &resolve)
            .await
            .unwrap_err();
        assert!(error.0.contains("not a review thread of PR #12"), "{error}");
        assert_eq!(gh.invocations().len(), 3);
    }

    // An already resolved thread, as on a retry, gets no second reply.
    let gh = setup(PR_HEAD, "identical", thread(12, "Acme", true));
    let done = GitForge::with_gh(gh.program())
        .apply(remote, &resolve)
        .await
        .unwrap();
    assert!(done.contains("already resolved"), "{done}");
    assert_eq!(gh.invocations().len(), 3);

    // At the head and containing the fix: one reply naming the commit, then the resolve.
    let gh = setup(PR_HEAD, "ahead", thread(12, "acme", false));
    let done = GitForge::with_gh(gh.program())
        .apply(remote, &resolve)
        .await
        .unwrap();
    assert!(
        done.starts_with("Resolved review thread PRRT_kw1"),
        "{done}"
    );
    let calls = gh.invocations();
    assert_eq!(calls.len(), 4);
    assert_eq!(calls[0], get_pull());
    assert_eq!(
        calls[1][3],
        format!("repos/acme/app/compare/{fixed_by}...{PR_HEAD}")
    );
    let mutation = &calls[3];
    assert!(mutation[4].contains("resolveReviewThread"), "{mutation:?}");
    assert_eq!(mutation[6], "id=PRRT_kw1");
    assert_eq!(
        mutation[8],
        format!("body=Guarded the null case.\n\nFixed in {fixed_by}.")
    );

    // A declined finding skips the compare and says it was declined (#713).
    let declined = RepositoryAction::ResolveReviewThread {
        number: 12.try_into().unwrap(),
        expected_head: PR_HEAD.into(),
        thread_id: "PRRT_kw1".into(),
        fixed_by: None,
        body: "Out of scope for this PR.".into(),
    };
    let gh = setup(PR_HEAD, "diverged", thread(12, "acme", false));
    let done = GitForge::with_gh(gh.program())
        .apply(remote, &declined)
        .await
        .unwrap();
    assert!(done.contains("as declined"), "{done}");
    let calls = gh.invocations();
    assert_eq!(calls.len(), 3);
    assert_eq!(
        calls[2][8],
        "body=Out of scope for this PR.\n\nDeclined: not changed."
    );
}

#[tokio::test]
async fn a_batch_resolve_pins_the_head_for_every_thread_and_reports_each() {
    use threadlane_core::forge::RepositoryAction;
    let remote = "https://github.test/acme/app.git";
    let fixed_by = "2223456789abcdef0123456789abcdef01234567";
    let batch = RepositoryAction::ResolveReviewThreads {
        number: 12.try_into().unwrap(),
        expected_head: PR_HEAD.into(),
        thread_ids: vec!["PRRT_a".into(), "PRRT_b".into(), "PRRT_c".into()],
        fixed_by: fixed_by.into(),
        body: "Fixed in the guard rewrite.".into(),
    };
    let thread = |number: u64, resolved: bool| {
        serde_json::json!({"data": {"node": {"isResolved": resolved,
            "pullRequest": {"number": number, "repository": {"nameWithOwner": "acme/app"}}}}})
        .to_string()
    };
    let setup = |head: &str| {
        let gh = gh_at(head);
        let dir = gh.dir.path();
        std::fs::write(dir.join("compare.json"), r#"{"status":"ahead"}"#).unwrap();
        std::fs::write(dir.join("thread.json"), thread(12, false)).unwrap();
        std::fs::write(dir.join("thread-PRRT_b.json"), thread(13, false)).unwrap();
        std::fs::write(dir.join("thread-PRRT_c.json"), thread(12, true)).unwrap();
        gh
    };

    // One thread of another PR fails; the others still go ahead, and each is reported.
    let gh = setup(PR_HEAD);
    let done = GitForge::with_gh(gh.program())
        .apply(remote, &batch)
        .await
        .unwrap();
    assert!(
        done.starts_with("2 of 3 review threads on PR #12 resolved"),
        "{done}"
    );
    assert!(
        done.contains("- PRRT_a: Resolved review thread PRRT_a"),
        "{done}"
    );
    assert!(
        done.contains("- PRRT_b: failed: PRRT_b is not a review thread of PR #12"),
        "{done}"
    );
    assert!(
        done.contains("- PRRT_c: Review thread PRRT_c was already resolved"),
        "{done}"
    );
    let calls = gh.invocations();
    // The head and the fix are checked again before every thread.
    assert_eq!(calls.iter().filter(|call| **call == get_pull()).count(), 3);
    let mutations: Vec<_> = calls
        .iter()
        .filter(|call| call.get(4).is_some_and(|q| q.starts_with("query=mutation")))
        .collect();
    assert_eq!(mutations.len(), 1, "{calls:?}");
    assert_eq!(mutations[0][6], "id=PRRT_a");
    assert_eq!(
        mutations[0][8],
        format!("body=Fixed in the guard rewrite.\n\nFixed in {fixed_by}.")
    );

    // The head moved: no thread is touched, and the call fails naming each.
    let gh = setup(OLD_HEAD);
    let error = GitForge::with_gh(gh.program())
        .apply(remote, &batch)
        .await
        .unwrap_err();
    assert!(!error.is_unknown(), "{error}");
    assert!(error.0.contains("0 of 3 review threads"), "{error}");
    for id in ["PRRT_a", "PRRT_b", "PRRT_c"] {
        assert!(error.0.contains(&format!("- {id}: failed:")), "{error}");
    }
    assert_eq!(gh.invocations(), [get_pull(), get_pull(), get_pull()]);
}

/// A reply-and-resolve write that runs out of time may have reached GitHub,
/// so that thread and the batch report an unknown outcome, while the other
/// threads still go ahead and a failed check before the write stays ordinary.
#[tokio::test]
async fn a_thread_write_that_timed_out_has_an_unknown_outcome() {
    use threadlane_core::forge::RepositoryAction;
    let remote = "https://github.test/acme/app.git";
    let fixed_by = "2223456789abcdef0123456789abcdef01234567";
    let resolve = |thread_ids: &[&str]| RepositoryAction::ResolveReviewThreads {
        number: 12.try_into().unwrap(),
        expected_head: PR_HEAD.into(),
        thread_ids: thread_ids.iter().map(|id| (*id).to_owned()).collect(),
        fixed_by: fixed_by.into(),
        body: "Fixed.".into(),
    };
    let gh = gh_at(PR_HEAD);
    let dir = gh.dir.path();
    std::fs::write(dir.join("compare.json"), r#"{"status":"ahead"}"#).unwrap();
    std::fs::write(
        dir.join("thread.json"),
        serde_json::json!({"data": {"node": {"isResolved": false,
            "pullRequest": {"number": 12, "repository": {"nameWithOwner": "acme/app"}}}}})
        .to_string(),
    )
    .unwrap();
    std::fs::write(dir.join("mutation_hangs-PRRT_a"), "").unwrap();
    let forge =
        GitForge::with_gh(gh.program()).with_gh_timeout(std::time::Duration::from_millis(500));

    let error = forge
        .apply(remote, &resolve(&["PRRT_a", "PRRT_b"]))
        .await
        .unwrap_err();
    assert!(
        dir.join("wrote_mutation-PRRT_a").exists(),
        "the write was sent"
    );
    assert!(error.is_unknown(), "{error}");
    assert!(error.0.contains("1 of 2 review threads"), "{error}");
    assert!(
        error.0.contains("- PRRT_a: outcome unknown: ")
            && error.0.contains("timed out after 500ms"),
        "{error}"
    );
    assert!(
        error.0.contains("- PRRT_b: Resolved review thread PRRT_b"),
        "{error}"
    );

    // The single form reports the same unknown outcome.
    let single = RepositoryAction::ResolveReviewThread {
        number: 12.try_into().unwrap(),
        expected_head: PR_HEAD.into(),
        thread_id: "PRRT_a".into(),
        fixed_by: Some(fixed_by.into()),
        body: "Fixed.".into(),
    };
    let error = forge.apply(remote, &single).await.unwrap_err();
    assert!(error.is_unknown(), "{error}");

    // A check before the write that fails changed nothing, so it stays ordinary.
    std::fs::remove_file(dir.join("compare.json")).unwrap();
    let error = forge
        .apply(remote, &resolve(&["PRRT_a"]))
        .await
        .unwrap_err();
    assert!(!error.is_unknown(), "{error}");
    assert!(error.0.contains("- PRRT_a: failed: "), "{error}");
}

#[tokio::test]
async fn a_fresh_review_is_requested_only_at_the_approved_head() {
    use threadlane_core::forge::RepositoryAction;
    let remote = "https://github.test/acme/app.git";
    let request = |reviewers: &[&str], comment: Option<&str>| RepositoryAction::RequestReview {
        number: 12.try_into().unwrap(),
        expected_head: PR_HEAD.into(),
        reviewers: reviewers.iter().map(|r| (*r).to_owned()).collect(),
        comment: comment.map(str::to_owned),
    };

    let gh = gh_at(OLD_HEAD);
    let error = GitForge::with_gh(gh.program())
        .apply(remote, &request(&["octocat"], Some("@coderabbitai review")))
        .await
        .unwrap_err();
    assert!(error.0.contains("no longer has expected head"), "{error}");
    assert_eq!(gh.invocations(), [get_pull()]);

    let gh = gh_at(PR_HEAD);
    let done = GitForge::with_gh(gh.program())
        .apply(
            remote,
            &request(&["octocat", "hubot"], Some("@coderabbitai review")),
        )
        .await
        .unwrap();
    assert!(done.contains("at 0123456789abcdef"), "{done}");
    assert_eq!(
        gh.invocations(),
        [
            get_pull(),
            [
                "api",
                "--hostname=github.test",
                "--method=POST",
                "repos/acme/app/pulls/12/requested_reviewers",
                "-f",
                "reviewers[]=octocat",
                "-f",
                "reviewers[]=hubot",
            ]
            .map(str::to_owned)
            .to_vec(),
            [
                "api",
                "--hostname=github.test",
                "--method=POST",
                "repos/acme/app/issues/12/comments",
                "-f",
                "body=@coderabbitai review",
            ]
            .map(str::to_owned)
            .to_vec(),
        ]
    );

    // A comment alone posts only the comment.
    let gh = gh_at(PR_HEAD);
    GitForge::with_gh(gh.program())
        .apply(remote, &request(&[], Some("@coderabbitai review")))
        .await
        .unwrap();
    assert_eq!(gh.invocations().len(), 2);
}

#[tokio::test]
async fn a_retarget_changes_only_an_open_pull_requests_base() {
    use threadlane_core::forge::RepositoryAction;
    let remote = "https://github.test/acme/app.git";
    let retarget = RepositoryAction::RetargetPullRequest {
        number: 12.try_into().unwrap(),
        base: "main".into(),
    };
    let gh_with = |state: &str, base: &str| {
        let gh = FakeGh::new();
        let pull = serde_json::json!({"state": state, "base": {"ref": base}});
        std::fs::write(gh.dir.path().join("pull.json"), pull.to_string()).unwrap();
        gh
    };
    let patch = [
        "api",
        "--hostname=github.test",
        "--method=PATCH",
        "repos/acme/app/pulls/12",
        "-f",
        "base=main",
    ]
    .map(str::to_owned)
    .to_vec();

    // Open onto a stale branch: read, then patched onto the new base.
    let gh = gh_with("open", "v2");
    let done = GitForge::with_gh(gh.program())
        .apply(remote, &retarget)
        .await
        .unwrap();
    assert_eq!(done, "Pull request #12 now targets main (was v2).");
    assert_eq!(gh.invocations(), [get_pull(), patch]);

    // Already on that base: nothing is changed.
    let gh = gh_with("open", "main");
    let done = GitForge::with_gh(gh.program())
        .apply(remote, &retarget)
        .await
        .unwrap();
    assert_eq!(done, "Pull request #12 already targets main.");
    assert_eq!(gh.invocations(), [get_pull()]);

    // Closed or merged: refused, nothing is changed.
    let gh = gh_with("closed", "v2");
    let refused = GitForge::with_gh(gh.program())
        .apply(remote, &retarget)
        .await
        .unwrap_err();
    assert!(refused.0.contains("#12 is not open"), "{refused}");
    assert_eq!(gh.invocations(), [get_pull()]);
}

#[tokio::test]
async fn a_tag_is_created_only_at_a_commit_where_none_exists_and_publishes_no_release() {
    use threadlane_core::forge::RepositoryAction;
    let remote = "https://github.test/acme/app.git";
    let tag = RepositoryAction::CreateTag {
        tag: "v1.2.3".into(),
        commit: PR_HEAD.into(),
    };
    let get = |path: &str| {
        ["api", "--hostname=github.test", "--method=GET", path]
            .map(str::to_owned)
            .to_vec()
    };
    let get_commit = get(&format!("repos/acme/app/git/commits/{PR_HEAD}"));
    let get_ref = get("repos/acme/app/git/ref/tags/v1.2.3");
    let ref_at = |sha: &str| serde_json::json!({"object": {"sha": sha}}).to_string();
    let a_commit = |gh: &FakeGh| {
        let commit = serde_json::json!({"sha": PR_HEAD}).to_string();
        std::fs::write(gh.dir.path().join("commit.json"), commit).unwrap();
    };

    // A commit with no such tag: the ref is created there, and nothing else runs.
    let gh = FakeGh::new();
    a_commit(&gh);
    let done = GitForge::with_gh(gh.program())
        .apply(remote, &tag)
        .await
        .unwrap();
    assert!(done.contains("Created ref refs/tags/v1.2.3 at"), "{done}");
    assert_eq!(
        gh.invocations(),
        [
            get_commit.clone(),
            get_ref.clone(),
            [
                "api",
                "--hostname=github.test",
                "--method=POST",
                "repos/acme/app/git/refs",
                "-f",
                "ref=refs/tags/v1.2.3",
                "-f",
                &format!("sha={PR_HEAD}"),
            ]
            .map(str::to_owned)
            .to_vec(),
        ]
    );

    // Not a commit, as an annotated tag object's SHA: refused, nothing written.
    let gh = FakeGh::new();
    let error = GitForge::with_gh(gh.program())
        .apply(remote, &tag)
        .await
        .unwrap_err();
    assert!(error.0.contains("is not a commit"), "{error}");
    assert_eq!(gh.invocations(), std::slice::from_ref(&get_commit));

    // Already a tag, at the approved commit or another: refused, nothing written.
    for at in [PR_HEAD, OLD_HEAD] {
        let gh = FakeGh::new();
        a_commit(&gh);
        std::fs::write(gh.dir.path().join("ref.json"), ref_at(at)).unwrap();
        let error = GitForge::with_gh(gh.program())
            .apply(remote, &tag)
            .await
            .unwrap_err();
        assert!(
            error.0.contains(&format!("already exists at {at}")),
            "{error}"
        );
        assert_eq!(gh.invocations(), [get_commit.clone(), get_ref.clone()]);
    }

    // The POST fails: an HTTP 4xx is a refusal; a lost answer may have
    // created the tag, so its outcome is unknown.
    for (stderr, unknown) in [
        ("gh: Reference already exists (HTTP 422)", false),
        (
            "Post \"https://api.github.test/\": connection reset by peer",
            true,
        ),
        ("gh: Bad Gateway (HTTP 502)", true),
    ] {
        let gh = FakeGh::new();
        a_commit(&gh);
        std::fs::write(gh.dir.path().join("refs_error"), stderr).unwrap();
        let error = GitForge::with_gh(gh.program())
            .apply(remote, &tag)
            .await
            .unwrap_err();
        assert_eq!(error.is_unknown(), unknown, "{error}");
        assert!(
            !unknown || error.0.contains("check refs/tags/v1.2.3"),
            "{error}"
        );
        assert_eq!(gh.invocations().len(), 3, "{stderr}");
    }

    // Build metadata's `+` is sent encoded in the ref lookup.
    let gh = FakeGh::new();
    a_commit(&gh);
    let build = RepositoryAction::CreateTag {
        tag: "v1.31.1+k3s1".into(),
        commit: PR_HEAD.into(),
    };
    GitForge::with_gh(gh.program())
        .apply(remote, &build)
        .await
        .unwrap();
    assert_eq!(
        gh.invocations()[1],
        get("repos/acme/app/git/ref/tags/v1.31.1%2Bk3s1")
    );
    assert!(
        gh.invocations()[2].contains(&"ref=refs/tags/v1.31.1+k3s1".to_owned()),
        "{:?}",
        gh.invocations()
    );
}

#[tokio::test]
async fn a_base_missing_from_the_remote_is_refused_before_anything_is_pushed() {
    let dir = tempfile::tempdir().unwrap();
    let (worktree, remote) = worktree_with_work(dir.path()).await;
    let gh = FakeGh::new();
    let forge = GitForge::with_gh(gh.program());
    let branch = task_branch(TASK);
    let revision = git(&worktree, &["rev-parse", "HEAD"]);
    let approved = ApprovedBranch {
        name: &branch,
        revision: revision.trim(),
    };
    let error = forge
        .open_draft_pull_request(
            &worktree,
            approved,
            "release",
            "t",
            "Body",
            "Engineer, T-0001",
        )
        .await
        .unwrap_err();
    assert!(error.0.contains("\"release\" does not exist"), "{error:?}");
    assert!(gh.invocations().is_empty(), "no pull request asked for");
    assert!(
        std::process::Command::new("git")
            .args(["rev-parse", "--verify", "--quiet", &branch])
            .current_dir(&remote)
            .output()
            .unwrap()
            .stdout
            .is_empty(),
        "nothing pushed"
    );

    git(&remote, &["branch", "release", "main"]);
    forge
        .open_draft_pull_request(
            &worktree,
            approved,
            "release",
            "t",
            "Body",
            "Engineer, T-0001",
        )
        .await
        .unwrap();
    let create = gh
        .invocations()
        .into_iter()
        .find(|call| call[1] == "create")
        .unwrap();
    assert_eq!(create[5..7], ["--base", "release"]);
}

#[tokio::test]
async fn a_batch_merge_pins_each_head_and_stops_at_the_first_that_moved() {
    use threadlane_core::forge::RepositoryAction;
    let gh = FakeGh::new();
    let forge = GitForge::with_gh(gh.program());
    let (a, b, c) = ("a".repeat(40), "b".repeat(40), "c".repeat(40));
    let batch = RepositoryAction::MergeBatch {
        pulls: vec![
            (12.try_into().unwrap(), a.clone()),
            (13.try_into().unwrap(), b.clone()),
            (14.try_into().unwrap(), c),
        ],
        method: Some(threadlane_core::forge::MergeMethod::Merge),
    };
    let error = forge
        .apply("https://github.test/acme/app.git", &batch)
        .await
        .unwrap_err();
    assert!(
        error.0.starts_with("batch stopped at #13"),
        "the hub reads this prefix (#746): {error}"
    );
    assert!(error.0.contains("merged #12"), "{error}");
    assert!(error.0.contains("HTTP 409"), "{error}");
    assert!(
        !error
            .0
            .contains(threadlane_core::forge::BATCH_MAY_HAVE_CHANGED),
        "a rejected merge is not linked: {error}"
    );
    let repo = "--repo=github.test/acme/app";
    assert_eq!(
        gh.without_draft_reads(),
        [
            vec![
                "pr".to_owned(),
                "merge".into(),
                "12".into(),
                "--merge".into(),
                format!("--match-head-commit={a}"),
                repo.into()
            ],
            vec![
                "pr".to_owned(),
                "view".into(),
                "12".into(),
                "--json=state".into(),
                "--jq=.state".into(),
                repo.into()
            ],
            vec![
                "pr".to_owned(),
                "merge".into(),
                "13".into(),
                "--merge".into(),
                format!("--match-head-commit={b}"),
                repo.into()
            ],
        ],
        "#14 is not attempted"
    );
}

#[tokio::test]
async fn a_batch_merge_stops_at_a_pull_request_that_was_only_queued() {
    use threadlane_core::forge::RepositoryAction;
    let gh = FakeGh::new();
    let forge = GitForge::with_gh(gh.program());
    let batch = RepositoryAction::MergeBatch {
        pulls: vec![
            (15.try_into().unwrap(), "a".repeat(40)),
            (16.try_into().unwrap(), "b".repeat(40)),
        ],
        method: Some(threadlane_core::forge::MergeMethod::Merge),
    };
    let error = forge
        .apply("https://github.test/acme/app.git", &batch)
        .await
        .unwrap_err();
    assert!(
        error.0.starts_with("batch stopped at #15"),
        "the hub reads this prefix (#746): {error}"
    );
    assert!(error.0.contains("none merged"), "{error}");
    assert!(error.0.contains("reports it OPEN"), "{error}");
    assert!(
        error
            .0
            .contains(threadlane_core::forge::BATCH_MAY_HAVE_CHANGED),
        "a queued PR is linked: {error}"
    );
    let calls = gh.without_draft_reads();
    assert_eq!(calls.len(), 2, "#16 is not attempted: {calls:?}");
    assert_eq!(calls[1][..3], ["pr", "view", "15"]);
}

#[tokio::test]
async fn a_batch_says_a_merge_whose_state_read_failed_may_have_merged() {
    use threadlane_core::forge::RepositoryAction;
    let gh = FakeGh::new();
    let forge = GitForge::with_gh(gh.program());
    std::fs::write(gh.dir.path().join("state_fails"), "").unwrap();
    let batch = RepositoryAction::MergeBatch {
        pulls: vec![
            (12.try_into().unwrap(), "a".repeat(40)),
            (16.try_into().unwrap(), "b".repeat(40)),
        ],
        method: Some(threadlane_core::forge::MergeMethod::Merge),
    };
    let error = forge
        .apply("https://github.test/acme/app.git", &batch)
        .await
        .unwrap_err();
    assert!(
        error.0.starts_with("batch stopped at #12"),
        "the hub links the stopped PR from this prefix (#746): {error}"
    );
    assert!(
        error
            .0
            .contains(threadlane_core::forge::BATCH_MAY_HAVE_CHANGED),
        "the hub links this PR: {error}"
    );
    assert_eq!(gh.without_draft_reads().len(), 2, "#16 is not attempted");
}

#[tokio::test]
async fn an_approved_image_is_pushed_to_its_own_branch_and_commented_once_approved() {
    use threadlane_core::forge::PullRequestImage;
    let dir = tempfile::tempdir().unwrap();
    let (worktree, remote) = worktree_with_work(dir.path()).await;
    let image = dir.path().join("shot.png");
    std::fs::write(&image, b"\x89PNG\r\n\x1a\nnot really pixels").unwrap();
    let blob = git(&worktree, &["hash-object", "--", image.to_str().unwrap()]);
    let head_before = git(&worktree, &["rev-parse", "HEAD"]);
    let gh = FakeGh::new();
    let forge = GitForge::with_gh(gh.program());
    let attachment = PullRequestImage {
        remote: "git@github.test:acme/app.git",
        number: std::num::NonZeroU64::new(7).unwrap(),
        image: &image,
        extension: "png",
        blob: blob.trim(),
        caption: "Settings page",
    };
    let first = forge.attach_image(&worktree, attachment).await.unwrap();
    // A retry makes the same commit, so its push is a no-op rather than a rejection.
    let again = forge.attach_image(&worktree, attachment).await.unwrap();
    assert_eq!(first, again);

    let branches = git(&remote, &["branch", "--list", "threadlane-assets/*"]);
    let branch = branches.trim().trim_start_matches("* ");
    assert!(branch.starts_with("threadlane-assets/"), "{branches}");
    let commit = git(&remote, &["rev-parse", branch]);
    let name = format!("{}.png", &blob.trim()[..12]);
    assert_eq!(
        git(&remote, &["ls-tree", "--name-only", commit.trim()]).trim(),
        name,
        "the commit holds only the image"
    );
    assert_eq!(
        git(&remote, &["rev-list", "--count", commit.trim()]).trim(),
        "1",
        "with no history of the repository"
    );
    let url = format!("https://github.test/acme/app/raw/{}/{name}", commit.trim());
    assert!(first.contains(&url), "{first}");
    assert_eq!(
        gh.invocations()[0],
        [
            "pr",
            "comment",
            "7",
            &format!("--body=![Settings page]({url})"),
            "--repo=github.test/acme/app",
        ]
    );
    assert_eq!(git(&worktree, &["rev-parse", "HEAD"]), head_before);
    assert!(
        git(&worktree, &["status", "--porcelain"]).trim().is_empty(),
        "the worktree and its index are untouched"
    );

    std::fs::write(&image, b"\x89PNG\r\n\x1a\nother pixels").unwrap();
    let error = forge.attach_image(&worktree, attachment).await.unwrap_err();
    assert!(error.0.contains("changed since it was approved"), "{error}");
    assert_eq!(gh.invocations().len(), 2, "a changed image is not posted");
}

#[tokio::test]
async fn a_stacked_pull_request_merges_through_the_async_api_at_the_pinned_head() {
    use threadlane_core::forge::RepositoryAction;
    let gh = FakeGh::new();
    let forge = GitForge::with_gh(gh.program());
    let head = "a".repeat(40);
    std::fs::write(
        gh.dir.path().join("pull.json"),
        r#"{"status":"merged","details":{"message":"done","sha":"m3rg3"}}"#,
    )
    .unwrap();
    let report = forge
        .apply(
            "https://github.test/acme/app.git",
            &RepositoryAction::Merge {
                number: 17.try_into().unwrap(),
                expected_head: head.clone(),
                method: Some(threadlane_core::forge::MergeMethod::Merge),
            },
        )
        .await
        .unwrap();
    assert!(report.contains("merge commit m3rg3"), "{report}");
    let host = "--hostname=github.test";
    assert_eq!(
        gh.without_draft_reads(),
        [
            vec![
                "pr".to_owned(),
                "merge".into(),
                "17".into(),
                "--merge".into(),
                format!("--match-head-commit={head}"),
                "--repo=github.test/acme/app".into(),
            ],
            vec![
                "api".to_owned(),
                host.into(),
                "--method=PUT".into(),
                "-f".into(),
                format!("sha={head}"),
                "-f".into(),
                "merge_method=merge".into(),
                "-f".into(),
                "merge_action=direct_merge".into(),
                "repos/acme/app/pulls/17/merge-async".into(),
            ],
            vec![
                "api".to_owned(),
                host.into(),
                "--method=GET".into(),
                "repos/acme/app/pulls/17/merge-async/u1".into(),
            ],
        ]
    );
}

#[tokio::test]
async fn an_async_merge_reported_merged_on_the_last_poll_is_merged() {
    use threadlane_core::forge::RepositoryAction;
    let gh = FakeGh::new();
    let forge = GitForge::with_gh(gh.program()).with_merge_poll(std::time::Duration::ZERO);
    std::fs::write(gh.dir.path().join("pending_polls"), "29").unwrap();
    std::fs::write(
        gh.dir.path().join("pull.json"),
        r#"{"status":"merged","details":{"sha":"m3rg3"}}"#,
    )
    .unwrap();
    let report = forge
        .apply(
            "https://github.test/acme/app.git",
            &RepositoryAction::Merge {
                number: 17.try_into().unwrap(),
                expected_head: "a".repeat(40),
                method: Some(threadlane_core::forge::MergeMethod::Merge),
            },
        )
        .await
        .unwrap();
    assert!(report.contains("merge commit m3rg3"), "{report}");
    let polls = std::fs::read_to_string(gh.dir.path().join("polls")).unwrap();
    assert_eq!(
        polls.trim(),
        "30",
        "the merged result came on the final poll"
    );
}

#[tokio::test]
async fn a_batch_refuses_the_async_merge_while_a_downstack_pull_request_is_open() {
    use threadlane_core::forge::RepositoryAction;
    let gh = FakeGh::new();
    let forge = GitForge::with_gh(gh.program());
    std::fs::write(
        gh.dir.path().join("pull.json"),
        r#"{"status":"merged","details":{"sha":"m3rg3"}}"#,
    )
    .unwrap();
    let batch = RepositoryAction::MergeBatch {
        pulls: vec![(17.try_into().unwrap(), "a".repeat(40))],
        method: Some(threadlane_core::forge::MergeMethod::Merge),
    };
    let remote = "https://github.test/acme/app.git";
    let report = forge.apply(remote, &batch).await.unwrap();
    assert!(
        report.contains("merged #17"),
        "with nothing open below: {report}"
    );

    std::fs::write(gh.dir.path().join("downstack"), "16\n").unwrap();
    let before = gh.invocations().len();
    let error = forge.apply(remote, &batch).await.unwrap_err();
    assert!(error.0.contains("open downstack PR #16"), "{error}");
    assert!(error.0.contains("none merged"), "{error}");
    let calls = gh.invocations();
    assert!(
        !calls[before..].iter().any(|call| call[0] == "api"),
        "the asynchronous merge is not attempted: {calls:?}"
    );
}

#[tokio::test]
async fn a_batch_counts_an_async_merge_as_merged_without_reading_its_state() {
    use threadlane_core::forge::RepositoryAction;
    let gh = FakeGh::new();
    let forge = GitForge::with_gh(gh.program());
    std::fs::write(
        gh.dir.path().join("pull.json"),
        r#"{"status":"merged","details":{"sha":"m3rg3"}}"#,
    )
    .unwrap();
    // A failing state read would stop the batch at #17, which did merge.
    std::fs::write(gh.dir.path().join("state_fails"), "").unwrap();
    let batch = RepositoryAction::MergeBatch {
        pulls: vec![(17.try_into().unwrap(), "a".repeat(40))],
        method: Some(threadlane_core::forge::MergeMethod::Merge),
    };
    let report = forge
        .apply("https://github.test/acme/app.git", &batch)
        .await
        .unwrap();
    assert_eq!(report, "merged #17 in order");
    assert!(
        !gh.invocations()
            .iter()
            .any(|call| call.contains(&"--json=state".to_owned())),
        "the confirmed merge is not read again"
    );
}

/// An asynchronous merge GitHub accepted but whose result was not read may
/// still merge, so the batch error says so; a merge GitHub ended otherwise
/// did not (#746).
#[tokio::test]
async fn a_batch_says_an_accepted_async_merge_left_unresolved_may_have_merged() {
    use threadlane_core::forge::{BATCH_MAY_HAVE_CHANGED, RepositoryAction};
    let batch = RepositoryAction::MergeBatch {
        pulls: vec![(17.try_into().unwrap(), "a".repeat(40))],
        method: Some(threadlane_core::forge::MergeMethod::Merge),
    };
    // Each case writes `pending_polls` and `pull.json`; a missing `pull.json` fails the poll.
    for (case, pending_polls, pull, may_have_merged) in [
        ("still pending", "100", None, true),
        ("failed poll", "0", None, true),
        (
            "failed",
            "0",
            Some(r#"{"status":"failed","details":{"message":"conflict"}}"#),
            false,
        ),
        (
            "enqueued",
            "0",
            Some(r#"{"status":"enqueued","details":{"message":"in the merge queue"}}"#),
            true,
        ),
        ("missing status", "0", Some(r#"{"details":{}}"#), true),
    ] {
        let gh = FakeGh::new();
        let forge = GitForge::with_gh(gh.program()).with_merge_poll(std::time::Duration::ZERO);
        std::fs::write(gh.dir.path().join("pending_polls"), pending_polls).unwrap();
        if let Some(pull) = pull {
            std::fs::write(gh.dir.path().join("pull.json"), pull).unwrap();
        }
        let error = forge
            .apply("https://github.test/acme/app.git", &batch)
            .await
            .unwrap_err();
        assert!(
            error.0.starts_with("batch stopped at #17"),
            "{case}: {error}"
        );
        assert_eq!(
            error.0.contains(BATCH_MAY_HAVE_CHANGED),
            may_have_merged,
            "{case}: {error}"
        );
    }
}

/// A merge or mark-ready write that runs out of time may have taken effect
/// on GitHub, so the batch says so; a single call reports the timeout as
/// before (#746).
#[tokio::test]
async fn a_batch_says_a_write_that_timed_out_may_have_taken_effect() {
    use threadlane_core::forge::{BATCH_MAY_BE_READY, BATCH_MAY_HAVE_CHANGED, RepositoryAction};
    let remote = "https://github.test/acme/app.git";
    let head = "a".repeat(40);
    let gh = FakeGh::new();
    let forge =
        GitForge::with_gh(gh.program()).with_gh_timeout(std::time::Duration::from_millis(500));
    let merge = |number: u64| RepositoryAction::MergeBatch {
        pulls: vec![
            (number.try_into().unwrap(), head.clone()),
            (19.try_into().unwrap(), head.clone()),
        ],
        method: Some(threadlane_core::forge::MergeMethod::Merge),
    };
    let stopped = |number: u64| {
        format!("batch stopped at #{number} (expected head {head}{BATCH_MAY_HAVE_CHANGED})")
    };

    let error = forge.apply(remote, &merge(18)).await.unwrap_err();
    assert!(
        gh.dir.path().join("wrote_18").exists(),
        "the merge was sent"
    );
    assert!(error.0.starts_with(&stopped(18)), "{error}");

    std::fs::write(gh.dir.path().join("put_hangs"), "").unwrap();
    let error = forge.apply(remote, &merge(17)).await.unwrap_err();
    assert!(gh.dir.path().join("wrote_put").exists(), "the PUT was sent");
    assert!(error.0.starts_with(&stopped(17)), "{error}");

    let ready = RepositoryAction::MarkReadyBatch {
        numbers: vec![18.try_into().unwrap(), 19.try_into().unwrap()],
    };
    let error = forge.apply(remote, &ready).await.unwrap_err();
    assert!(
        error.0.starts_with(&format!(
            "batch stopped at #18 ({BATCH_MAY_BE_READY}), none"
        )),
        "{error}"
    );

    let single = RepositoryAction::Merge {
        number: 18.try_into().unwrap(),
        expected_head: head.clone(),
        method: Some(threadlane_core::forge::MergeMethod::Merge),
    };
    let error = forge.apply(remote, &single).await.unwrap_err();
    assert!(error.0.contains("timed out after 500ms"), "{error}");
    assert!(
        !gh.invocations()
            .iter()
            .any(|call| call.contains(&"19".to_owned())),
        "#19 is never attempted"
    );
}

#[tokio::test]
async fn a_batch_mark_ready_goes_in_order_and_stops_at_the_first_that_fails() {
    use threadlane_core::forge::RepositoryAction;
    let gh = FakeGh::new();
    let forge = GitForge::with_gh(gh.program());
    let batch = RepositoryAction::MarkReadyBatch {
        numbers: vec![
            12.try_into().unwrap(),
            13.try_into().unwrap(),
            14.try_into().unwrap(),
        ],
    };
    let error = forge
        .apply("https://github.test/acme/app.git", &batch)
        .await
        .unwrap_err();
    assert!(
        error.0.starts_with("batch stopped at #13"),
        "the hub reads this prefix (#746): {error}"
    );
    assert!(error.0.contains("marked #12 ready"), "{error}");
    let repo = "--repo=github.test/acme/app";
    assert_eq!(
        gh.invocations(),
        [
            vec!["pr".to_owned(), "ready".into(), "12".into(), repo.into()],
            vec!["pr".to_owned(), "ready".into(), "13".into(), repo.into()],
        ],
        "#14 is not attempted"
    );
    let done = RepositoryAction::MarkReadyBatch {
        numbers: vec![14.try_into().unwrap(), 12.try_into().unwrap()],
    };
    let out = forge
        .apply("https://github.test/acme/app.git", &done)
        .await
        .unwrap();
    assert_eq!(out, "marked #14, #12 ready in order");
}

#[tokio::test]
async fn a_merge_without_a_method_uses_the_repository_default() {
    use threadlane_core::forge::{MergeMethod, RepositoryAction};
    let head = "a".repeat(40);
    let merge = |method| RepositoryAction::Merge {
        number: 12.try_into().unwrap(),
        expected_head: head.clone(),
        method,
    };
    let read = vec![
        "api".to_owned(),
        "--hostname=github.test".into(),
        "--method=GET".into(),
        "--jq=[.allow_merge_commit, .allow_squash_merge, .allow_rebase_merge]".into(),
        "repos/acme/app".into(),
    ];
    let pr_merge = |flag: &str| {
        vec![
            "pr".to_owned(),
            "merge".into(),
            "12".into(),
            flag.into(),
            format!("--match-head-commit={head}"),
            "--repo=github.test/acme/app".into(),
        ]
    };
    // (repository settings as `gh --jq` prints them, method asked, merge flag)
    for (settings, method, flag) in [
        (Some("[false,true,false]"), None, "--squash"),
        (Some("[false,false,true]"), None, "--rebase"),
        (Some("[true,true,true]"), None, "--merge"),
        // Settings hidden without push access: a merge commit, as before.
        (Some("[null,null,null]"), None, "--merge"),
        (None, None, "--merge"),
        (
            Some("[false,true,false]"),
            Some(MergeMethod::Rebase),
            "--rebase",
        ),
    ] {
        let gh = FakeGh::new();
        if let Some(settings) = settings {
            std::fs::write(gh.dir.path().join("repo.json"), settings).unwrap();
        }
        GitForge::with_gh(gh.program())
            .apply("https://github.test/acme/app.git", &merge(method))
            .await
            .unwrap();
        let expected = if method.is_some() {
            vec![pr_merge(flag)]
        } else {
            vec![read.clone(), pr_merge(flag)]
        };
        assert_eq!(
            gh.without_draft_reads(),
            expected,
            "{settings:?} {method:?}"
        );
    }
    let gh = FakeGh::new();
    std::fs::write(gh.dir.path().join("repo.json"), "[false,false,false]").unwrap();
    let error = GitForge::with_gh(gh.program())
        .apply("https://github.test/acme/app.git", &merge(None))
        .await
        .unwrap_err();
    assert!(error.0.contains("allows no merge method"), "{error}");
    assert_eq!(gh.invocations(), [read], "nothing is merged");
}

#[tokio::test]
async fn a_squash_batch_squashes_each_pull_request_through_either_api() {
    use threadlane_core::forge::{MergeMethod, RepositoryAction};
    let gh = FakeGh::new();
    std::fs::write(
        gh.dir.path().join("pull.json"),
        r#"{"status":"merged","details":{"sha":"m3rg3"}}"#,
    )
    .unwrap();
    let batch = RepositoryAction::MergeBatch {
        pulls: vec![
            (12.try_into().unwrap(), "a".repeat(40)),
            (17.try_into().unwrap(), "b".repeat(40)),
        ],
        method: Some(MergeMethod::Squash),
    };
    GitForge::with_gh(gh.program())
        .apply("https://github.test/acme/app.git", &batch)
        .await
        .unwrap();
    let calls = gh.invocations();
    let merges: Vec<_> = calls
        .iter()
        .filter(|call| call[..2] == ["pr", "merge"])
        .collect();
    assert_eq!(merges.len(), 2, "{calls:?}");
    assert!(merges.iter().all(|call| call[3] == "--squash"), "{calls:?}");
    assert!(
        calls
            .iter()
            .any(|call| call.contains(&"merge_method=squash".to_owned())),
        "the stacked one squashes through the asynchronous API too: {calls:?}"
    );
    assert!(
        !calls
            .iter()
            .any(|call| call.last().is_some_and(|last| last == "repos/acme/app")),
        "a named method reads no settings"
    );
}

#[tokio::test]
async fn an_approved_merge_marks_a_draft_ready_first_and_says_so() {
    use threadlane_core::forge::RepositoryAction;
    let gh = FakeGh::new();
    let head = "a".repeat(40);
    std::fs::write(gh.dir.path().join("draft-12"), format!("true {head}\n")).unwrap();
    let report = GitForge::with_gh(gh.program())
        .apply(
            "https://github.test/acme/app.git",
            &RepositoryAction::Merge {
                number: 12.try_into().unwrap(),
                expected_head: head.clone(),
                method: Some(threadlane_core::forge::MergeMethod::Merge),
            },
        )
        .await
        .unwrap();
    assert!(
        report.starts_with("Marked draft PR #12 ready for review"),
        "{report}"
    );
    let repo = "--repo=github.test/acme/app";
    assert_eq!(
        gh.invocations(),
        [
            vec![
                "pr",
                "view",
                "12",
                "--json=isDraft,headRefOid",
                "--jq=\"\\(.isDraft) \\(.headRefOid)\"",
                repo
            ],
            vec!["pr", "ready", "12", repo],
            vec![
                "pr",
                "merge",
                "12",
                "--merge",
                &format!("--match-head-commit={head}"),
                repo
            ],
        ],
        "the draft is published before the merge, on the same call (#978)"
    );
}

#[tokio::test]
async fn a_draft_that_cannot_be_marked_ready_is_not_merged() {
    use threadlane_core::forge::RepositoryAction;
    let gh = FakeGh::new();
    std::fs::write(
        gh.dir.path().join("draft-12"),
        format!("true {}\n", "a".repeat(40)),
    )
    .unwrap();
    std::fs::write(gh.dir.path().join("ready_fails"), "").unwrap();
    let error = GitForge::with_gh(gh.program())
        .apply(
            "https://github.test/acme/app.git",
            &RepositoryAction::Merge {
                number: 12.try_into().unwrap(),
                expected_head: "a".repeat(40),
                method: Some(threadlane_core::forge::MergeMethod::Merge),
            },
        )
        .await
        .unwrap_err();
    assert!(
        error
            .0
            .contains("PR #12 is a draft and could not be marked ready"),
        "{error}"
    );
    assert!(error.0.contains("HTTP 403"), "{error}");
    assert!(
        gh.invocations().iter().all(|call| call[1] != "merge"),
        "nothing is merged: {:?}",
        gh.invocations()
    );
}

#[tokio::test]
async fn a_batch_marks_only_its_drafts_ready_and_reports_them() {
    use threadlane_core::forge::RepositoryAction;
    let gh = FakeGh::new();
    std::fs::write(
        gh.dir.path().join("draft-14"),
        format!("true {}\n", "c".repeat(40)),
    )
    .unwrap();
    let batch = RepositoryAction::MergeBatch {
        pulls: vec![
            (12.try_into().unwrap(), "a".repeat(40)),
            (14.try_into().unwrap(), "c".repeat(40)),
        ],
        method: Some(threadlane_core::forge::MergeMethod::Merge),
    };
    let report = GitForge::with_gh(gh.program())
        .apply("https://github.test/acme/app.git", &batch)
        .await
        .unwrap();
    assert_eq!(
        report,
        "merged #12, #14 in order (marked draft #14 ready for review first)"
    );
    let readied: Vec<_> = gh
        .invocations()
        .into_iter()
        .filter(|call| call[1] == "ready")
        .map(|call| call[2].clone())
        .collect();
    assert_eq!(readied, ["14"], "only the draft is marked ready");
}

/// The approval covered the reviewed head only, and `gh pr ready` takes no
/// head pin: a draft whose head moved stays a draft, and the merge refuses
/// it on its own pin.
#[tokio::test]
async fn a_draft_whose_head_moved_is_not_published() {
    use threadlane_core::forge::RepositoryAction;
    let gh = FakeGh::new();
    std::fs::write(
        gh.dir.path().join("draft-13"),
        format!("true {}\n", "b".repeat(40)),
    )
    .unwrap();
    let error = GitForge::with_gh(gh.program())
        .apply(
            "https://github.test/acme/app.git",
            &RepositoryAction::Merge {
                number: 13.try_into().unwrap(),
                expected_head: "a".repeat(40),
                method: Some(threadlane_core::forge::MergeMethod::Merge),
            },
        )
        .await
        .unwrap_err();
    assert!(error.0.contains("Head branch was modified"), "{error}");
    assert!(!error.0.contains("Marked draft"), "{error}");
    assert!(
        gh.invocations().iter().all(|call| call[1] != "ready"),
        "the moved draft is not published: {:?}",
        gh.invocations()
    );
}

/// A draft state that cannot be read leaves the merge as it was before #978.
#[tokio::test]
async fn an_unreadable_draft_state_merges_as_before() {
    use threadlane_core::forge::RepositoryAction;
    let gh = FakeGh::new();
    std::fs::write(gh.dir.path().join("draft_unreadable"), "").unwrap();
    let head = "a".repeat(40);
    let report = GitForge::with_gh(gh.program())
        .apply(
            "https://github.test/acme/app.git",
            &RepositoryAction::Merge {
                number: 12.try_into().unwrap(),
                expected_head: head.clone(),
                method: Some(threadlane_core::forge::MergeMethod::Merge),
            },
        )
        .await
        .unwrap();
    assert!(!report.contains("Marked draft"), "{report}");
    let calls = gh.invocations();
    assert!(calls.iter().all(|call| call[1] != "ready"), "{calls:?}");
    assert!(
        calls.iter().any(|call| call[1] == "merge"
            && call.contains(&format!("--match-head-commit={head}"))),
        "{calls:?}"
    );
}

/// A batch that stops after readying a draft keeps the hub's
/// `batch stopped at #N (expected head ...)` prefix and names the draft.
#[tokio::test]
async fn a_batch_stopped_at_a_readied_draft_keeps_its_prefix() {
    use threadlane_core::forge::RepositoryAction;
    let gh = FakeGh::new();
    let head = "a".repeat(40);
    std::fs::write(gh.dir.path().join("draft-14"), format!("true {head}\n")).unwrap();
    std::fs::write(gh.dir.path().join("merge_fails-14"), "").unwrap();
    let error = GitForge::with_gh(gh.program())
        .apply(
            "https://github.test/acme/app.git",
            &RepositoryAction::MergeBatch {
                pulls: vec![
                    (12.try_into().unwrap(), "c".repeat(40)),
                    (14.try_into().unwrap(), head.clone()),
                ],
                method: Some(threadlane_core::forge::MergeMethod::Merge),
            },
        )
        .await
        .unwrap_err();
    assert!(
        error.0.starts_with(&format!(
            "batch stopped at #14 (expected head {head}{}), merged #12 (marked draft #14 \
             ready for review first), the rest not attempted: ",
            threadlane_core::forge::BATCH_MARKED_READY
        )),
        "{error}"
    );
    assert!(error.0.contains("Head branch was modified"), "{error}");
}
