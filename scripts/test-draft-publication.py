#!/usr/bin/env python3
"""Exercise the publication worker with a bare Git remote and fake GitHub."""

import argparse
import json
import os
from pathlib import Path
import shlex
import subprocess
import tempfile
import time
import unittest

PARENT = "threadlane-blood/parent"
CHILD = "threadlane-blood/child"
REPO = "fixture/repo"
PULL = f"https://github.com/{REPO}/pull/7"
TITLE = "fix: preserve the complete reviewed title when publishing a draft pull request"

MOCK_SSH = """
import os, shlex, sys
from pathlib import Path

assert sys.argv[1] == "git@github.com", sys.argv
program, path = shlex.split(sys.argv[2])
assert program in ("git-upload-pack", "git-receive-pack"), program
assert path == "fixture/repo.git", path
remote = Path(os.environ["FIXTURE"]) / "origin.git"
os.execvp(program, [program, str(remote)])
"""

MOCK_GH = """
import json, os, sys
from pathlib import Path

root = Path(os.environ["FIXTURE"])
args = sys.argv[1:]
with (root / "gh-log").open("a") as log:
    print(json.dumps(args), file=log)
action = args[:2]
pull = root / "pull"
if action == ["repo", "view"]:
    print("fixture/repo")
elif action == ["pr", "list"]:
    if (root / "list-error").exists():
        sys.exit("mock GitHub unavailable")
    print("[" + pull.read_text() + "]" if pull.exists() else "[]")
elif action == ["pr", "view"]:
    if not pull.exists():
        sys.exit("no existing pull request")
    print(json.loads(pull.read_text())["url"])
elif action == ["pr", "create"]:
    if pull.exists():
        sys.exit("duplicate draft")
    assert args[args.index("--repo") + 1] == "github.com/fixture/repo", args
    assert "--draft" in args, args
    base = args[args.index("--base") + 1]
    head = args[args.index("--head") + 1]
    url = "https://github.com/fixture/repo/pull/7"
    pull.write_text(json.dumps(dict(url=url, baseRefName=base, headRefName=head,
                                    isCrossRepository=False)))
    if (root / "lost-create-response").exists():
        sys.exit("mock connection dropped after creating the draft")
    print(url)
else:
    sys.exit(f"unexpected GitHub call {args}")
"""


class Publication(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="draft-publication-")
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        home, tools, state = (self.root / name for name in ("home", "bin", "state"))
        for path in (home, tools, state):
            path.mkdir()
        self.repo = self.root / "repo"
        self.remote = self.root / "origin.git"
        self.child = home / ".threadlane-worktrees" / "child"
        self.env = dict(
            HOME=str(home), PATH=f"{tools}{os.pathsep}{os.defpath}",
            THREADLANE_BLOOD_HOME=str(state), THREADLANE_SPACES=str(state),
            FIXTURE=tmp.name, GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1",
            GIT_SSH_COMMAND=shlex.quote(str(tools / "ssh")), GIT_SSH_VARIANT="simple",
            GIT_TERMINAL_PROMPT="0",
        )
        for name, source in (("gh", MOCK_GH), ("ssh", MOCK_SSH)):
            executable = tools / name
            executable.write_text("#!/usr/bin/env python3\n" + source)
            executable.chmod(0o700)
        self.git("init", "-q", "-b", "main", self.repo, cwd=self.root)
        self.git("init", "-q", "--bare", "-b", "main", self.remote, cwd=self.root)
        self.git("config", "user.name", "Fixture")
        self.git("config", "user.email", "fixture@example.test")
        self.git("remote", "add", "origin", "git@github.com:fixture/repo.git")
        self.git("commit", "-qm", "root", "--allow-empty")
        self.main_sha = self.git("rev-parse", "HEAD")
        self.git("push", "-q", "origin", "main")
        self.git("switch", "-qc", PARENT)
        (self.repo / "parent.txt").write_text("local parent work\n")
        self.git("add", "parent.txt")
        self.git("commit", "-qm", "parent")
        self.parent_sha = self.git("rev-parse", "HEAD")
        self.git("switch", "-q", "main")
        self.git("worktree", "add", "-qb", CHILD, self.child, PARENT)
        # Model the metadata already present in worktrees created before the fix.
        self.git("config", f"branch.{CHILD}.threadlane-base", self.parent_sha)
        (self.child / "child.txt").write_text("child work\n")
        self.git("add", "child.txt", cwd=self.child)
        self.git("commit", "-qm", "child", cwd=self.child)
        self.head = self.git("rev-parse", "HEAD", cwd=self.child)
        self.attempts = 0

    def git(self, *args, cwd=None):
        result = subprocess.run(
            ["git", *args], cwd=cwd or self.repo, env=self.env,
            check=True, capture_output=True, text=True,
        )
        return result.stdout.strip()

    def remote_ref(self, branch):
        return self.git("for-each-ref", "--format=%(objectname)",
                        f"refs/heads/{branch}", cwd=self.remote)

    def writes(self):
        log = self.root / "gh-log"
        return [args for line in log.read_text().splitlines()
                if (args := json.loads(line))[:2] == ["pr", "create"]] if log.exists() else []

    def attempt(self, *, title=TITLE, summary="Partial mapping.", base=None, answer=None, while_waiting=None):
        self.attempts += 1
        job = self.root / f".job-{self.attempts}"
        job.mkdir()
        ticket = dict(node="Local", agent=0, tree="child", prompt="Private fixture instructions",
                      publish=True, review=True, base=PARENT)
        if title is not None:
            deed = dict(act="pull_request", title=title, text=summary)
            if base:
                deed["base"] = base
            ticket["deeds"] = [deed]
        (job / "ticket").write_text(json.dumps(ticket))
        args = [BINARY, "--threadlane-worker", str(job)]
        question = ""
        with subprocess.Popen(args, cwd=self.repo, env=self.env) as worker:
            try:
                deadline = time.monotonic() + 15
                while worker.poll() is None and time.monotonic() < deadline:
                    prompt = next(job.glob(".ask-*/question"), None)
                    if prompt and not question:
                        question = prompt.read_text()
                        self.assertIsNotNone(answer, f"Unexpected approval question: {question}")
                        self.assertIn(self.head, question)
                        self.assertNotIn(ticket["prompt"], question)
                        self.assertIn(f"Publish the task branch: {title}\n   {summary}", question)
                        target = base or PARENT
                        self.assertIn(f"into {target} at {self.remote_ref(target)}", question)
                        if while_waiting:
                            while_waiting()
                        (prompt.parent / "answer").write_text(answer)
                    time.sleep(0.02)
                self.assertEqual(worker.poll(), 0, question)
            finally:
                if worker.poll() is None:
                    worker.kill()
            self.assertEqual(bool(question), answer is not None, question)
        return json.loads((job / "result").read_text())

    def assert_published(self, result):
        self.assertEqual(result["status"], "Done", result)
        self.assertEqual(result["output"], f"Draft pull request: {PULL}")

    def test_manual_draft_keeps_instructions_private(self):
        self.git("push", "-q", "origin", PARENT)
        self.assert_published(self.attempt(answer="allow"))
        create, = self.writes()
        self.assertEqual(create[create.index("--title") + 1], TITLE)
        self.assertEqual(create[create.index("--body") + 1], "Partial mapping.")

    def test_missing_or_placeholder_wording_stops_before_approval(self):
        self.git("push", "-q", "origin", PARENT)
        for title, summary in ((None, ""), ("Threadlane task", "Summary"), ("t-219", "Summary"), ("Threadlane task T-219", "Summary"),
                               ("threadlane task t-219", "Summary"), (TITLE, "  ")):
            with self.subTest(title=title):
                result = self.attempt(title=title, summary=summary)
                self.assertIn("descriptive title", result["output"])
                self.assertEqual(self.remote_ref(CHILD), "")
                self.assertEqual(self.writes(), [])

    def test_missing_and_stale_base_never_publish(self):
        self.git("update-ref", f"refs/remotes/origin/{PARENT}", self.parent_sha)
        result = self.attempt()
        self.assertIn(f"Base {PARENT} is missing on origin", result["output"])
        self.assertIn("separate approved request", result["output"])
        self.assertEqual(self.remote_ref(PARENT), "")
        self.assertEqual(self.remote_ref(CHILD), "")
        self.assertEqual(self.writes(), [])
        self.assertEqual(self.git("rev-parse", "HEAD", cwd=self.child), self.head)

    def test_base_exists_but_does_not_cover_local_parent(self):
        self.git("push", "-q", "origin", f"main:refs/heads/{PARENT}")
        result = self.attempt()
        self.assertIn("starting history", result["output"])
        self.assertEqual(self.remote_ref(PARENT), self.main_sha)
        self.assertEqual(self.remote_ref(CHILD), "")
        self.assertEqual(self.writes(), [])

    def test_parent_first_then_decline_reject_retry_and_reuse_draft(self):
        self.git("push", "-q", "origin", PARENT)
        self.assertEqual(self.attempt(answer="deny")["status"], "Declined")
        self.assertEqual(self.remote_ref(CHILD), "")
        hook = self.remote / "hooks" / "pre-receive"
        hook.write_text("#!/bin/sh\nexit 1\n")
        hook.chmod(0o700)
        result = self.attempt(answer="allow")
        self.assertIn(f"Push of {CHILD} for base {PARENT} failed", result["output"])
        self.assertEqual(self.remote_ref(CHILD), "")
        self.assertEqual(self.writes(), [])
        hook.unlink()
        (self.root / "lost-create-response").touch()
        result = self.attempt(answer="allow")
        self.assertIn("could not confirm a draft", result["output"])
        create, = self.writes()
        self.assertEqual(create[create.index("--title") + 1], TITLE)
        self.assertEqual(self.remote_ref(CHILD), self.head)
        (self.child / "more.txt").write_text("follow-up\n")
        self.git("add", "more.txt", cwd=self.child)
        self.git("commit", "-qm", "follow-up", cwd=self.child)
        self.head = self.git("rev-parse", "HEAD", cwd=self.child)
        self.assert_published(self.attempt(answer="allow"))
        self.assertEqual(self.remote_ref(CHILD), self.head)
        self.assertEqual(self.remote_ref(PARENT), self.parent_sha)
        self.assert_published(self.attempt(answer="allow"))
        self.assertEqual(len(self.writes()), 1)

    def test_base_disappears_while_review_waits(self):
        self.git("push", "-q", "origin", PARENT)
        result = self.attempt(answer="allow", while_waiting=lambda: self.git(
            "update-ref", "-d", f"refs/heads/{PARENT}", cwd=self.remote,
        ))
        self.assertIn("missing on origin", result["output"])
        self.assertEqual(self.remote_ref(CHILD), "")
        self.assertEqual(self.writes(), [])

    def test_base_advances_without_changing_reviewed_comparison(self):
        self.git("push", "-q", "origin", PARENT)

        def advance_base():
            self.git("switch", "-q", PARENT)
            self.git("commit", "-qm", "unrelated base advance", "--allow-empty")
            self.git("push", "-q", "origin", PARENT)

        self.assert_published(self.attempt(answer="allow", while_waiting=advance_base))
        self.assertEqual(self.remote_ref(CHILD), self.head)
        self.assertEqual(len(self.writes()), 1)

    def test_base_advances_and_changes_reviewed_comparison(self):
        self.git("push", "-q", "origin", PARENT)
        first = self.head
        self.git("commit", "-qm", "second child commit", "--allow-empty", cwd=self.child)
        self.head = self.git("rev-parse", "HEAD", cwd=self.child)
        result = self.attempt(answer="allow", while_waiting=lambda: self.git(
            "push", "-q", "origin", f"{first}:refs/heads/{PARENT}", cwd=self.child,
        ))
        self.assertIn("changed while waiting for approval", result["output"])
        self.assertEqual(self.remote_ref(CHILD), "")
        self.assertEqual(self.writes(), [])

    def test_base_rewrite_with_same_merge_base_requires_review(self):
        self.git("switch", "-q", PARENT)
        self.git("commit", "-qm", "previous base advance", "--allow-empty")
        self.git("push", "-q", "origin", PARENT)
        old_base = self.git("rev-parse", "HEAD")
        self.git("switch", "-qc", "rewritten", self.parent_sha)
        self.git("commit", "-qm", "rewritten base advance", "--allow-empty")
        rewritten = self.git("rev-parse", "HEAD")
        result = self.attempt(answer="allow", while_waiting=lambda: self.git(
            "push", "-q", f"--force-with-lease=refs/heads/{PARENT}:{old_base}", "origin", f"{rewritten}:refs/heads/{PARENT}",
        ))
        self.assertIn("changed while waiting for approval", result["output"])
        self.assertEqual(self.remote_ref(CHILD), "")
        self.assertEqual(self.writes(), [])

    def test_ambiguous_merge_base_stops_before_approval(self):
        tree = self.git("rev-parse", f"{self.parent_sha}^{{tree}}")
        left = self.git("commit-tree", tree, "-p", self.parent_sha, "-m", "left")
        right = self.git("commit-tree", tree, "-p", self.parent_sha, "-m", "right")
        target = self.git("commit-tree", tree, "-p", left, "-p", right, "-m", "target")
        self.head = self.git("commit-tree", tree, "-p", right, "-p", left, "-m", "head")
        self.git("reset", "--hard", self.head, cwd=self.child)
        self.git("push", "-q", "origin", f"{target}:refs/heads/{PARENT}")
        self.assertEqual(len(self.git("merge-base", "--all", target, self.head).splitlines()), 2)
        result = self.attempt()
        self.assertIn("unambiguous shared comparison", result["output"])
        self.assertEqual(self.remote_ref(CHILD), "")
        self.assertEqual(self.writes(), [])

    def test_head_moves_while_review_waits(self):
        self.git("push", "-q", "origin", PARENT)

        def advance_head():
            self.git("commit", "-qm", "new head", "--allow-empty", cwd=self.child)

        result = self.attempt(answer="allow", while_waiting=advance_head)
        self.assertIn("changed while waiting for approval", result["output"])
        self.assertEqual(self.remote_ref(CHILD), "")
        self.assertEqual(self.writes(), [])

    def test_reviewed_base_change_requires_isolating_child_commits(self):
        self.assertIn("starting history", self.attempt(base="main")["output"])
        self.git("rebase", "--onto", "main", PARENT, cwd=self.child)
        self.head = self.git("rev-parse", "HEAD", cwd=self.child)
        result = self.attempt(base="main", answer="allow")
        self.assert_published(result)
        self.assertEqual(self.remote_ref(PARENT), "")
        self.assertEqual(self.git("diff", "--name-only", "main...HEAD", cwd=self.child), "child.txt")

    def test_github_read_failure_does_not_push_or_create(self):
        self.git("push", "-q", "origin", PARENT)
        (self.root / "list-error").touch()
        self.assertIn("Cannot check for an open pull request", self.attempt()["output"])
        self.assertEqual(self.remote_ref(CHILD), "")
        self.assertEqual(self.writes(), [])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda path: str(Path(path).resolve(strict=True)))
    args, tests = parser.parse_known_args()
    BINARY = args.binary
    unittest.main(argv=[__file__, *tests])
