#!/usr/bin/env python3
"""Test the CI scope using real Git history and raw path/type changes."""
from pathlib import Path
import os
import subprocess
import tempfile
import unittest

from ci_scope import classify, choose


class ScopeTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.previous = Path.cwd()
        os.chdir(self.temp.name)
        self.addCleanup(self.temp.cleanup)
        self.addCleanup(os.chdir, self.previous)
        self.git("init", "-q", "-b", "main")
        self.git("config", "user.name", "Fixture")
        self.git("config", "user.email", "fixture@localhost")
        self.git("config", "core.autocrlf", "false")
        for path in ("README.md", "blood/README.md", "blood/graph.blood",
                     "blood/faces.blood", "blood/policy.blood", "package.lock",
                     "workspace.blood", "pkg/identity/identity.blood",
                     "blood/store.blood", "relay/test/relay.test.mjs", "relay/src/index.ts", "website/site.js",
                     ".github/workflows/blood.yml", "scripts/ci_scope.py"):
            self.write(path, "initial\n")
        self.base = self.commit()
        self.git("switch", "-q", "-c", "test-pr")

    def git(self, *args):
        return subprocess.check_output(["git", *args], stderr=subprocess.PIPE).decode().strip()

    def write(self, path, text):
        path = Path(path)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def commit(self):
        self.git("add", "-A")
        self.git("commit", "-qm", "fixture")
        return self.git("rev-parse", "HEAD")

    def merge(self, head, base=None, extra=None):
        base = base or self.base
        self.git("switch", "-q", "--detach", base)
        self.git("merge", "--no-ff", "--no-commit", head)
        if extra:
            self.write(extra, "merge-only change\n")
            self.git("add", "-A")
        self.git("commit", "-qm", "synthetic PR merge")
        return self.git("rev-parse", "HEAD")

    def run_case(self, paths, mode, branch="test-pr", force=False):
        for path in paths:
            self.write(path, "changed\n")
        head = self.commit()
        checkout = self.merge(head)
        plan = classify(self.base, head, checkout, branch, force)
        self.assertEqual(plan.mode, mode, plan)
        return plan

    def test_docs(self):
        self.run_case(["README.md", "blood/README.md"], "docs")

    def test_affected_files_and_docs(self):
        plan = self.run_case(["blood/graph.blood", "blood/faces.blood", "README.md"], "quick")
        self.assertEqual(plan.targets, ("faces.blood", "graph.blood"))

    def test_relay_tests_only(self):
        self.run_case(["relay/test/relay.test.mjs", "README.md"], "relay")

    def test_website_only_preserves_existing_separate_validation(self):
        self.run_case(["website/site.js", "README.md"], "site")

    def test_shared_store_policy_and_deps_are_full(self):
        for path in ["blood/policy.blood", "blood/store.blood", "package.lock",
                     "workspace.blood", "pkg/identity/identity.blood",
                     "relay/src/index.ts", ".github/workflows/blood.yml", "scripts/ci_scope.py",
                     "blood/unknown.blood", "blood/palette.blood", "ios/main.m"]:
            with self.subTest(path=path):
                self.assertEqual(choose(((path, "100644", "100644", "M"),)).mode, "full")

    def test_mixed_domains_are_full(self):
        self.run_case(["blood/faces.blood", "relay/test/relay.test.mjs"], "full")

    def test_explicit_full(self):
        self.run_case(["blood/graph.blood"], "full", force=True)

    def test_consolidated_full(self):
        self.run_case(["blood/graph.blood"], "full", branch="integration/wave")

    def test_rename_and_new_paths_are_full(self):
        self.git("mv", "blood/graph.blood", "blood/graph-renamed.blood")
        head = self.commit()
        checkout = self.merge(head)
        self.assertEqual(classify(self.base, head, checkout, "test-pr", False).mode, "full")

    def test_type_permission_and_unusual_paths_are_full(self):
        for row in [("README.md", "100644", "120000", "T"),
                    ("README.md", "100644", "100755", "M"),
                    ("README.md\nmode=docs", "100644", "100644", "M"),
                    ("blood/faces.blood", "100644", "000000", "D")]:
            self.assertEqual(choose((row,)).mode, "full")

    def test_exact_parents_and_checkout_required(self):
        self.write("README.md", "changed\n")
        head = self.commit()
        self.assertEqual(classify(self.base, head, head, "test-pr", False).mode, "full")
        checkout = self.merge(head)
        self.assertEqual(classify(head, self.base, checkout, "test-pr", False).mode, "full")
        self.assertEqual(classify(self.base, head, "0"*40, "test-pr", False).mode, "full")

    def test_merge_only_change_is_full(self):
        self.write("README.md", "changed\n")
        head = self.commit()
        checkout = self.merge(head, extra="blood/policy.blood")
        self.assertEqual(classify(self.base, head, checkout, "test-pr", False).mode, "full")

    def test_branch_contains_merge_commits_is_full(self):
        self.git("switch", "-q", "-c", "other")
        self.write("blood/faces.blood", "changed\n")
        other = self.commit()
        self.git("switch", "-q", "test-pr")
        self.write("blood/graph.blood", "changed\n")
        self.commit()
        self.git("merge", "-q", "--no-ff", "-m", "combine", other)
        head = self.git("rev-parse", "HEAD")
        checkout = self.merge(head)
        self.assertEqual(classify(self.base, head, checkout, "test-pr", False).mode, "full")

    def test_diff_relative_to_exact_merge_even_if_base_advanced(self):
        self.write("blood/faces.blood", "changed in PR\n")
        head = self.commit()
        self.git("switch", "-q", "main")
        self.write("blood/store.blood", "already reviewed on main\n")
        base = self.commit()
        checkout = self.merge(head, base)
        self.assertEqual(classify(base, head, checkout, "test-pr", False).mode, "quick")


class DailyWorkflowTests(unittest.TestCase):
    def setUp(self):
        self.workflow = (Path(__file__).resolve().parent.parent
                         / ".github/workflows/blood.yml").read_text()

    def test_only_daily_and_manual_triggers(self):
        trigger = self.workflow.split("\non:\n", 1)[1].split("\npermissions:", 1)[0]
        self.assertEqual([line.strip() for line in trigger.splitlines()
                          if line.startswith("  ") and not line.startswith("    ")],
                         ["schedule:", "workflow_dispatch:"])
        self.assertEqual(trigger.count("- cron:"), 1)
        self.assertIn("default: false", trigger)

    def test_daily_validation_is_full(self):
        self.assertNotIn("steps.plan.outputs", self.workflow)
        for command in ("blood check", "blood lint", "blood test",
                        "python3 -B scripts/test-blood-cache.py"):
            self.assertIn(f"      - run: {command}\n", self.workflow)
        self.assertIn("hashFiles('package.lock')", self.workflow)
        self.assertNotIn("hashFiles('blood/package.lock')", self.workflow)
        for command in ("blood check", "blood lint", "blood test"):
            self.assertNotIn(f"      - run: {command}\n        working-directory: blood", self.workflow)
        self.assertIn("|| '[\"linux-x86_64\"]'", self.workflow)

    def test_publish_requires_manual_main_and_all_platforms(self):
        self.assertIn("github.event_name == 'workflow_dispatch' && inputs.publish && github.ref == 'refs/heads/main'", self.workflow)
        self.assertIn("inputs.publish || inputs.worker_target == 'all'", self.workflow)
        self.assertIn('["linux-x86_64","linux-arm64","macos-arm64"]', self.workflow)
        self.assertIn("needs: check", self.workflow)
        self.assertIn("name: Pack the worker for this build", self.workflow)


if __name__ == "__main__":
    unittest.main()
