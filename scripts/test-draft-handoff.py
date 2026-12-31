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

LINUX = "threadlane-blood/T-48-linux"
MAC = "threadlane-blood/T-48-mac"
REPO = "fixture/repo"
PULL = f"https://github.com/{REPO}/pull/1147"
SUPERSEDES_LINE = "Superseded merged draft: "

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
    permission = "READ" if (root / "deny").exists() else "WRITE"
    print(permission if "viewerPermission" in args else "fixture/repo")
elif action == ["pr", "list"]:
    if (root / "error").exists():
        sys.exit("offline")
    row = json.loads(pull.read_text())
    print(json.dumps([row] if row["state"] == "OPEN" and row["headRefName"] == args[args.index("--head")+1] else []))
elif action == ["pr", "view"]:
    row = json.loads(pull.read_text())
    print(json.dumps(row))
elif action == ["pr", "create"]:
    assert args[args.index("--head") + 1] in ("threadlane-blood/T-48-mac", "threadlane-blood/T-48-linux")
    assert "--draft" in args
    print("https://github.com/fixture/repo/pull/1174")
elif action == ["api", "repos/fixture/repo/issues/7"]:
    print(json.dumps(dict(title="Feature", pull_request={})))
elif action == ["api", "repos/fixture/repo/pulls/7"]:
    row = json.loads(pull.read_text())
    jq = args[args.index("--jq") + 1] if "--jq" in args else ""
    if jq == ".base.ref":
        print(row["baseRefName"])
    elif "base.ref" in jq:
        print(f"{row['headRefOid']} {row['headRefName']} {row['baseRefName']}")
    else:
        print(f"{row['headRefName']} {row['headRefOid']}")
elif action == ["pr", "ready"]:
    print("marked ready")
else:
    sys.exit("unknown")
"""


class Publication(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="draft-handoff-")
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        home, tools, state = (self.root / name for name in ("home", "bin", "state"))
        for path in (home, tools, state):
            path.mkdir()
        self.repo = self.root / "linux"
        self.remote = self.root / "origin.git"
        self.mac = home / ".threadlane-worktrees" / "T-48-mac"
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
        self.git("switch", "-qc", LINUX)
        (self.repo / "parent.txt").write_text("local parent work\n")
        self.git("add", "parent.txt")
        self.git("commit", "-qm", "parent")
        self.linux_sha = self.git("rev-parse", "HEAD")
        self.git("push", "-q", "origin", LINUX)
        self.linux = self.repo
        self.repo = self.root / "mac"
        self.git("clone", "-q", "git@github.com:fixture/repo.git", self.repo, cwd=self.root)
        self.git("config", "user.name", "Fixture")
        self.git("config", "user.email", "fixture@example.test")
        self.git("config", f"branch.{MAC}.threadlane-owned", self.linux_sha)
        self.row = dict(url=PULL, headRefName=LINUX, headRefOid=self.linux_sha,
                        state="OPEN", baseRefName="main", isCrossRepository=False)
        self.prior = dict(tree="T-48-linux", node="Office-Linux", url=PULL)
        self.record()
        self.checkout()

    def record(self):
        (self.root / "pull").write_text(json.dumps(self.row))

    def checkout(self):
        self.git("worktree", "add", "-qb", MAC, self.mac, self.linux_sha)
        # Model the metadata already present in worktrees created before the fix.
        self.git("config", f"branch.{MAC}.threadlane-base", self.linux_sha)
        (self.mac / "child.txt").write_text("child work\n")
        self.git("add", "child.txt", cwd=self.mac)
        self.git("commit", "-qm", "T-48-mac", cwd=self.mac)
        self.head = self.git("rev-parse", "HEAD", cwd=self.mac)
        self.attempts = 0
        self.question = ""

    def git(self, *args, cwd=None):
        result = subprocess.run(
            ["git", *args], cwd=cwd or self.repo, env=self.env,
            check=True, capture_output=True, text=True,
        )
        return result.stdout.strip()

    def has_commit(self, sha):
        result = subprocess.run(
            ["git", "cat-file", "-e", f"{sha}^{{commit}}"], cwd=self.repo,
            env=self.env, capture_output=True, text=True,
        )
        return result.returncode == 0

    def advance_base(self, files):
        self.git("switch", "-q", "main", cwd=self.linux)
        for path, content in files.items():
            (self.linux / path).write_text(content)
            self.git("add", path, cwd=self.linux)
        self.git("commit", "-qm", "base advance", cwd=self.linux)
        sha = self.git("rev-parse", "HEAD", cwd=self.linux)
        self.git("push", "-q", "origin", "main", cwd=self.linux)
        return sha

    def remote_ref(self, branch):
        return self.git("for-each-ref", "--format=%(objectname)",
                        f"refs/heads/{branch}", cwd=self.remote)

    def writes(self):
        log = self.root / "gh-log"
        return [args for line in log.read_text().splitlines()
                if (args := json.loads(line))[:2] == ["pr", "create"]] if log.exists() else []

    def attempt(self, *, typed=False, replace=None, answer=None, while_waiting=None, wip=False, ready=False):
        self.attempts += 1
        self.question = ""
        job = self.root / f".job-{self.attempts}"
        job.mkdir()
        ticket = dict(node="Local", agent=0, tree="T-48-mac", prompt="Fix: fixture",
                      publish=True, review=True, base="main", drafts=[self.prior])
        if ready:
            ticket["deeds"] = [dict(act="ready", number=7)]
        if typed:
            deed = dict(act="pull_request", title="Fix: fixture", text="Fixture")
            if replace:
                deed["replace"] = replace
            if wip:
                deed["wip"] = True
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
                        self.question = question
                        if while_waiting:
                            while_waiting()
                        (prompt.parent / "answer").write_text(answer)
                    time.sleep(0.02)
                self.assertEqual(worker.poll(), 0, question)
            finally:
                if worker.poll() is None:
                    worker.kill()
            result = json.loads((job / "result").read_text())
            self.assertEqual(bool(question), answer is not None, result)
        return result

    def test_handoff(self):
        result = self.attempt(answer="allow")
        self.assertEqual(result["output"], PULL)
        self.assertIn(PULL, self.question)
        self.assertIn(LINUX, self.question)
        self.assertIn(self.linux_sha, self.question)
        self.assertIn(self.head, self.question)
        self.assertEqual(self.remote_ref(LINUX), self.head)
        self.assertEqual(self.remote_ref(MAC), "")
        self.assertEqual(self.writes(), [])


    def assert_unchanged(self):
        self.assertEqual(self.remote_ref(LINUX), self.linux_sha)
        self.assertEqual(self.remote_ref(MAC), "")
        self.assertEqual(self.writes(), [])
        self.assertEqual(self.git("rev-parse", "HEAD", cwd=self.mac), self.head)

    def test_typed_decline_and_retry_after_lost_response(self):
        self.prior["url"] = ""
        self.assertEqual(self.attempt(typed=True, answer="deny")["status"], "Declined")
        self.assert_unchanged()
        self.assertIn(PULL, self.attempt(typed=True, answer="allow")["output"])
        self.row["headRefOid"] = self.head
        self.record()
        self.assertIn(PULL, self.attempt(typed=True, answer="allow")["output"])
        self.assertEqual(self.remote_ref(MAC), "")
        self.assertEqual(self.writes(), [])

    def test_read_failure_wrong_pr_fork_and_write_denial(self):
        for field, value in (("url", PULL+"1"), ("headRefName", MAC),
                             ("headRefOid", self.main_sha), ("isCrossRepository", True),
                             ("state", "CLOSED")):
            original = self.row[field]
            self.row[field] = value
            self.record()
            self.attempt()
            self.row[field] = original
        self.record()
        for marker in ("deny", "error"):
            (self.root / marker).touch()
            self.attempt(typed=True)
            (self.root / marker).unlink()
        self.git("remote", "set-url", "--push", "origin", "git@github.com:other/repo.git")
        self.attempt()
        self.assert_unchanged()

    def test_unpublished_work_and_checkout_change(self):
        self.git("commit", "-qm", "unpublished", "--allow-empty", cwd=self.linux)
        unpublished = self.git("rev-parse", "HEAD", cwd=self.linux)
        self.prior["pending"] = True
        self.assertIn("unpublished", self.attempt()["output"])
        self.assertEqual(self.git("rev-parse", "HEAD", cwd=self.linux), unpublished)
        self.prior["pending"] = False
        unsaved = self.mac / "unsaved"
        unsaved.write_text("keep me")
        self.attempt()
        self.assertEqual(unsaved.read_text(), "keep me")
        unsaved.unlink()
        self.git("switch", "--detach", "-q", cwd=self.mac)
        self.attempt()
        self.assert_unchanged()

    def merged_prior(self):
        self.prior = dict(tree="T-48-mac", node="Local", url=PULL)
        self.row = dict(url=PULL, headRefName=MAC, headRefOid=self.linux_sha,
                        state="MERGED", baseRefName="main", isCrossRepository=False)
        self.record()

    def test_merged_prior_requires_public_wording_before_approval(self):
        self.merged_prior()
        result = self.attempt()
        self.assertEqual(result["status"], "Publish failed")
        self.assertIn("descriptive title and public summary", result["output"])
        self.assert_unchanged()
        self.assertEqual(self.attempt(typed=True, answer="deny")["status"], "Declined")
        self.assertIn("Fix: fixture", self.question)
        self.assertIn("Fixture", self.question)
        self.assert_unchanged()

    def test_merged_prior_typed_request_opens_a_new_draft(self):
        self.merged_prior()
        result = self.attempt(typed=True, answer="allow")
        self.assertEqual(result["status"], "Done")
        self.assertIn("Open a new draft", self.question)
        self.assertIn("Do this on GitHub", self.question)
        self.assertIn("Fix: fixture", self.question)
        self.assertIn("Fixture", self.question)
        self.assertEqual(result["output"].splitlines(), [
            f"Draft pull request: https://github.com/fixture/repo/pull/1174",
            f"{SUPERSEDES_LINE}{PULL}",
        ])
        self.assertEqual(self.remote_ref(MAC), self.head)
        self.assertEqual(len(self.writes()), 1)
        args = self.writes()[0]
        self.assertEqual(args[args.index("--title") + 1], "Fix: fixture")
        self.assertEqual(args[args.index("--body") + 1], "Fixture")

    def test_remote_moves_during_approval(self):
        def move():
            self.git("update-ref", f"refs/heads/{LINUX}", self.main_sha, cwd=self.remote)
            self.row["headRefOid"] = self.main_sha
            self.record()
        result = self.attempt(answer="allow", while_waiting=move)
        self.assertIn("changed", result["output"])
        self.assertEqual(self.remote_ref(LINUX), self.main_sha)
        self.assertEqual(self.remote_ref(MAC), "")
        self.assertEqual(self.writes(), [])

    def test_new_local_commit_during_approval(self):
        result = self.attempt(answer="allow", while_waiting=lambda: self.git(
            "commit", "-qm", "keep", "--allow-empty", cwd=self.mac))
        self.assertIn("changed", result["output"])
        self.assertNotEqual(self.git("rev-parse", "HEAD", cwd=self.mac), self.head)
        self.assertEqual(self.remote_ref(LINUX), self.linux_sha)
        self.assertEqual(self.writes(), [])

    def test_local_parent_and_multiple_push_urls(self):
        self.git("config", f"branch.{MAC}.threadlane-owned", self.head)
        self.assertIn("starting history", self.attempt()["output"])
        self.git("config", f"branch.{MAC}.threadlane-owned", self.linux_sha)
        for repo in ("fixture/repo", "other/repo"):
            self.git("remote", "set-url", "--add", "--push", "origin", f"git@github.com:{repo}.git")
        self.attempt()
        self.assert_unchanged()

    def test_permission_lost_during_approval(self):
        self.attempt(typed=True, answer="allow",
                     while_waiting=lambda: (self.root / "deny").touch())
        self.assert_unchanged()

    def test_lost_push_response_rechecks_original(self):
        shim = self.root / "bin" / "git"
        shim.write_text("""#!/bin/sh
/usr/bin/git "$@" || exit $?
case " $* " in
  *" push --quiet "*) exit 1 ;;
esac
""")
        shim.chmod(0o700)
        result = self.attempt(answer="allow")
        self.assertIn("Could not confirm", result["output"])
        self.assertEqual(self.remote_ref(LINUX), self.head)
        shim.unlink()
        self.row["headRefOid"] = self.head
        self.record()
        self.assertEqual(self.attempt(answer="allow")["output"], PULL)
        self.assertEqual(self.remote_ref(MAC), "")
        self.assertEqual(self.writes(), [])

    def test_remote_moves_between_recheck_and_push(self):
        # The new remote head is still an ancestor of the approved revision.
        # A plain push would succeed, but the mismatched exact lease must stop it.
        shim = self.root / "bin" / "git"
        shim.write_text(f"""#!/bin/sh
case " $* " in
  *" push --quiet "*) /usr/bin/git --git-dir="$FIXTURE/origin.git" update-ref refs/heads/{LINUX} {self.main_sha} || exit $? ;;
esac
exec /usr/bin/git "$@"
""")
        shim.chmod(0o700)
        result = self.attempt(answer="allow")
        self.assertIn("Could not confirm", result["output"])
        self.assertEqual(self.remote_ref(LINUX), self.main_sha)
        self.assertEqual(self.remote_ref(MAC), "")
        self.assertEqual(self.writes(), [])

    def test_push_failure_keeps_both_branches(self):
        hook = self.remote / "hooks" / "pre-receive"
        hook.write_text("#!/bin/sh\nexit 1\n")
        hook.chmod(0o700)
        result = self.attempt(answer="allow")
        self.assertNotEqual(result["status"], "Done")
        self.assert_unchanged()

    def test_clean_diverged_base_updates_without_rebase(self):
        base_sha = self.advance_base({"base-only.txt": "base work\n"})
        result = self.attempt(answer="allow")
        self.assertEqual(result["output"], PULL)
        self.assertIn(f"targeting main at {base_sha}", self.question)
        self.assertEqual(self.remote_ref(LINUX), self.head)
        self.assertEqual(self.remote_ref(MAC), "")
        self.assertEqual(self.git("rev-parse", "HEAD", cwd=self.mac), self.head)
        self.assertFalse((self.mac / "base-only.txt").exists())
        self.assertEqual(self.git("status", "--porcelain", cwd=self.mac), "")
        self.assertEqual(self.writes(), [])

    def test_conflicting_base_stops_before_approval_with_paths_and_base(self):
        base_sha = self.advance_base({"child.txt": "base work\n"})
        result = self.attempt()
        output = result["output"]
        self.assertNotEqual(result["output"], PULL)
        self.assertIn(f"conflicts with main at {base_sha}", output)
        self.assertIn("child.txt", output)
        self.assertIn("Nothing was pushed", output)
        self.assertEqual(self.question, "")
        self.assert_unchanged()
        self.assertEqual(self.remote_ref("main"), base_sha)
        self.assertEqual((self.mac / "child.txt").read_text(), "child work\n")

    def test_unavailable_base_object_fails_closed_before_approval(self):
        base_sha = self.advance_base({"base-only.txt": "base work\n"})
        (self.root / "block-fetch").touch()
        shim = self.root / "bin" / "git"
        shim.write_text("""#!/bin/sh
if [ -f "$FIXTURE/block-fetch" ]; then
  case " $* " in
    *" fetch "*) exit 1 ;;
  esac
fi
exec /usr/bin/git "$@"
""")
        shim.chmod(0o700)
        result = self.attempt()
        self.assertIn(f"Base main at {base_sha} is not available locally", result["output"])
        self.assertIn("Nothing was pushed", result["output"])
        self.assertEqual(self.question, "")
        self.assert_unchanged()
        self.assertFalse(self.has_commit(base_sha))

    def test_base_conflicts_after_approval_fails_closed_without_push(self):
        moved = ""

        def move():
            nonlocal moved
            moved = self.advance_base({"child.txt": "base later\n"})

        result = self.attempt(answer="allow", while_waiting=move)
        self.assertNotEqual(result["output"], PULL)
        self.assertIn(f"conflicts with main at {moved}", result["output"])
        self.assertIn("child.txt", result["output"])
        self.assertIn("Nothing was pushed", result["output"])
        self.assert_unchanged()
        self.assertEqual(self.remote_ref("main"), moved)

    def test_explicit_wip_conflicting_update_needs_separate_owner_decision(self):
        base_sha = self.advance_base({"child.txt": "base work\n"})
        normal = self.attempt(typed=True)
        self.assertIn(f"conflicts with main at {base_sha}", normal["output"])
        self.assertEqual(self.question, "")
        self.assert_unchanged()
        denied = self.attempt(typed=True, wip=True, answer="deny")
        self.assertEqual(denied["status"], "Declined")
        self.assertIn("WIP draft:", self.question)
        self.assertIn("intentionally conflicts", self.question)
        self.assertIn("child.txt", self.question)
        self.assertIn(f"main at {base_sha}", self.question)
        self.assert_unchanged()
        allowed = self.attempt(typed=True, wip=True, answer="allow")
        self.assertIn(PULL, allowed["output"])
        self.assertEqual(self.remote_ref(LINUX), self.head)
        self.assertEqual(self.remote_ref(MAC), "")
        self.assertEqual(self.git("rev-parse", "HEAD", cwd=self.mac), self.head)
        self.assertEqual((self.mac / "child.txt").read_text(), "child work\n")
        self.assertEqual(self.writes(), [])

    def test_conflicting_wip_update_still_requires_exact_remote_ownership(self):
        base_sha = self.advance_base({"child.txt": "base work\n"})
        self.git("remote", "set-url", "--push", "origin", "git@github.com:other/repo.git")
        result = self.attempt(typed=True, wip=True)
        self.assertIn("ownership or write access", result["output"])
        self.assertEqual(self.question, "")
        self.assert_unchanged()
        self.assertEqual(self.remote_ref("main"), base_sha)

    def test_ready_stops_before_approval_when_conflicting(self):
        base_sha = self.advance_base({"parent.txt": "base work\n"})
        result = self.attempt(ready=True)
        self.assertNotEqual(result["output"], PULL)
        self.assertIn(f"conflicts with main at {base_sha}", result["output"])
        self.assertIn("parent.txt", result["output"])
        self.assertIn("Nothing was changed", result["output"])
        self.assertEqual(self.question, "")
        self.assert_unchanged()
        self.assertEqual(self.ready_calls(), [])

    def test_ready_allows_clean_diverged_base(self):
        base_sha = self.advance_base({"base-only.txt": "base work\n"})
        result = self.attempt(ready=True, answer="allow")
        self.assertEqual(result["status"], "Done")
        self.assertIn("Mark #7", self.question)
        self.assertEqual(len(self.ready_calls()), 1)
        self.assertEqual(self.remote_ref("main"), base_sha)

    def ready_calls(self):
        log = self.root / "gh-log"
        return [json.loads(line) for line in log.read_text().splitlines()
                if json.loads(line)[:2] == ["pr", "ready"]] if log.exists() else []

    def test_ready_conflict_after_approval_fails_closed_without_ready(self):
        moved = ""

        def move():
            nonlocal moved
            moved = self.advance_base({"parent.txt": "base later\n"})

        result = self.attempt(ready=True, answer="allow", while_waiting=move)
        self.assertNotEqual(result["status"], "Done")
        self.assertIn(f"conflicts with main at {moved}", result["output"])
        self.assertIn("parent.txt", result["output"])
        self.assertIn("Nothing was changed", result["output"])
        self.assertEqual(self.ready_calls(), [])
        self.assert_unchanged()
        self.assertEqual(self.remote_ref("main"), moved)

    def test_replacement_requires_separate_request(self):
        self.git("rebase", "--onto", "main", self.linux_sha, cwd=self.mac)
        self.git("config", f"branch.{MAC}.threadlane-owned", self.main_sha)
        self.head = self.git("rev-parse", "HEAD", cwd=self.mac)
        self.assertIn("replacement", self.attempt()["output"])
        self.attempt(typed=True, replace=9)
        self.attempt(typed=True, replace=1147, answer="deny")
        self.assertIn("remain open", self.question)
        self.assertIn(PULL, self.question)
        self.assertIn(MAC, self.question)
        self.assert_unchanged()
        result = self.attempt(typed=True, replace=1147, answer="allow")
        self.assertIn("/1174", result["output"])
        self.assertEqual(self.remote_ref(LINUX), self.linux_sha)
        self.assertEqual(self.remote_ref(MAC), self.head)
        self.attempt(typed=True, replace=1147)
        self.assertEqual(len(self.writes()), 1)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda path: str(Path(path).resolve(strict=True)))
    args, tests = parser.parse_known_args()
    BINARY = args.binary
    unittest.main(argv=[__file__, *tests])
