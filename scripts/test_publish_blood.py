"""Exercise the publication boundary with local archives and a fake gh process."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import publish_blood as release


class Publication(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.addCleanup(os.chdir, Path.cwd())
        os.chdir(directory.name)
        self.sha = "a" * 40
        self.main = self.sha
        self.tag = "v0.2.3"
        self.tag_sha = self.sha
        self.archives = ["Threadlane-Blood-0.2.3-" + suffix for suffix in release.TARGETS.values()]
        self.refs = []
        self.releases = []
        self.writes = []
        self.fail = None
        self.old = {release.BETA: b'{"version":"0.2.2"}', release.PAIR[0]: b"old signature"}
        self.beta = self.old.copy()
        self.stable = None
        for prefix in ["Threadlane", "Threadlane-Blood"]:
            for suffix in release.TARGETS.values():
                name = f"{prefix}-0.2.3-{suffix}"
                Path(name).write_text(name)
        subprocess.run([Path(release.__file__).with_name("pack-blood.sh").resolve(),
                        "--manifest", "."], check=True)
        for name in ["threadlane-update.json", "threadlane-update.json.sig",
                     "threadlane-release.json.sig", release.PAIR[0]]:
            Path(name).write_text("fixture " + name)
        Path("notes").write_text("# Threadlane 0.2.3\n")
        for mock in [patch.object(release, "NOTES", Path("notes")),
                     patch.dict(os.environ, GITHUB_SHA=self.sha),
                     patch("subprocess.check_output", self.fake)]:
            mock.start()
            self.addCleanup(mock.stop)

    def fake(self, args, text):
        command, action, *rest = args
        self.assertEqual(command, "gh")
        if action == "api":
            path = rest[-1].split("{repo}/")[1]
            if self.fail == path:
                raise RuntimeError(path)
            return json.dumps({
                "git/matching-refs/tags/" + self.tag: self.refs,
                "releases": [[], self.releases],
                "releases/latest": self.stable or {"tag_name": "v0.2.1"},
                "git/ref/heads/main": {"object": {"sha": self.main}},
                "git/ref/tags/" + self.tag: {"object": {"sha": self.tag_sha}},
                "releases/tags/blood": {"prerelease": True, "assets": self.assets(self.beta)},
            }[path])
        self.assertEqual(action, "release")
        op, tag, *params = rest
        if op == "create":
            self.writes.append(op)
            self.assertEqual(tag, self.tag)
            self.assertEqual(params[params.index("--target") + 1], self.sha)
            if self.fail == op:
                raise RuntimeError("HTTP 403")
            files = params[params.index("--notes-file") + 2:]
            self.assertEqual(len(files), 12)
            self.original = {name: Path(name).read_bytes() for name in files}
            self.stable = {"tag_name": tag, "assets": self.assets(self.original)}
            self.refs = [{"ref": "refs/tags/" + tag}]
            self.releases = [self.stable]
            if self.fail == "digest":
                self.stable["assets"][0]["digest"] = "bad"
            return
        if op == "download":
            if tag == self.tag:
                self.assertEqual(set(params[3::2]), set(self.original))
                data = self.original
            else:
                self.assertEqual(tag, "blood")
                data = {name: self.beta[name] for name in release.PAIR}
            for name, contents in data.items():
                Path(params[1], name).write_bytes(contents)
            return
        self.assertEqual(tag, "blood")
        self.assertEqual(op, "upload")
        for name in params:
            if name == "--clobber":
                continue
            key = Path(name).name
            self.assertEqual("--clobber" in params, key in release.PAIR)
            if key not in release.PAIR:
                self.assertNotIn(key, self.beta)
            self.writes.append(key)
            if self.fail == ("before", key):
                raise RuntimeError("interrupted before acceptance")
            self.beta[key] = Path(name).read_bytes()
            if self.fail == key and Path(name).parent.name in ("", "stable"):
                raise RuntimeError("interrupted upload")

    @staticmethod
    def assets(files):
        import hashlib
        return [{"name": name, "digest": "sha256:" + hashlib.sha256(data).hexdigest(),
                 "state": "uploaded"} for name, data in files.items()]

    def test_success(self):
        release.publish()
        self.assertEqual(self.writes[0], "create")
        self.assertEqual(self.writes[-2:], release.PAIR)
        self.assertEqual(len(self.writes), 6)

    def test_preflight(self):
        for field, value in [("main", "b" * 40), ("refs", [{}]),
                             ("releases", [{"tag_name": self.tag, "draft": True}]),
                             ("fail", "releases")]:
            with self.subTest(field=field), patch.object(self, field, value):
                with self.assertRaises(RuntimeError):
                    release.publish()
                self.assertEqual(self.writes, [])
        self.beta["Threadlane-Blood-0.2.3-macos-arm64.zip"] = b"other"
        with self.assertRaises(RuntimeError):
            release.publish()
        self.assertEqual(self.writes, [])

    def test_spent_version(self):
        Path("threadlane-release.json").write_bytes(self.old[release.BETA])
        with self.assertRaisesRegex(RuntimeError, "already exposed"):
            release.publish()
        self.assertFalse(self.writes)

    def test_corrupt_archive(self):
        Path("Threadlane-0.2.3-linux-arm64.tar.gz").write_bytes(b"wrong")
        with self.assertRaisesRegex(RuntimeError, "Wrong digest"):
            release.publish()
        self.assertFalse(self.writes)

    def test_incomplete_package(self):
        Path("threadlane-update.json.sig").unlink()
        with self.assertRaises(FileNotFoundError):
            release.publish()
        self.assertEqual(self.writes, [])

    def test_stable_failure(self):
        for failure in ["create", "digest"]:
            self.fail = failure
            with self.assertRaises(RuntimeError):
                release.publish()
            self.assertEqual(self.beta, self.old)
            self.assertEqual(self.writes.pop(), "create")
            self.assertFalse(self.writes)

    def interrupt(self, key):
        self.fail = key
        with self.assertRaisesRegex(RuntimeError, "interrupted"):
            release.publish()
        self.fail = None
        for name in release.PAIR:
            self.assertEqual(self.beta[name], self.old[name])

    def test_each_interruption_then_resume_and_noop(self):
        for key in self.archives + release.PAIR:
            with self.subTest(key=key):
                self.beta = self.old.copy()
                self.stable = None
                self.refs = []
                self.releases = []
                self.writes.clear()
                self.interrupt(key)
                # A fresh job need not produce byte-identical archives or signatures.
                Path(self.archives[-1]).write_bytes(b"rebuilt " + key.encode())
                Path(release.PAIR[0]).write_text("resigned " + key)
                subprocess.run([Path(release.__file__).with_name("pack-blood.sh").resolve(),
                                "--manifest", "."], check=True)
                release.publish()
                for name in self.archives + release.PAIR:
                    self.assertEqual(self.beta[name], self.original[name])
                self.assertEqual(self.writes.count("create"), 1)
                before = self.writes.copy()
                release.publish()
                self.assertEqual(self.writes, before)

    def test_repeated_failures(self):
        for key in self.archives + release.PAIR * 2:
            self.interrupt(key)
        release.publish()
        self.assertEqual(self.writes.count("create"), 1)
        for key in self.archives:
            self.assertEqual(self.writes.count(key), 1)
        for name in release.PAIR:
            self.assertEqual(self.beta[name], self.original[name])

    def test_repeated_failure_before_acceptance(self):
        key = self.archives[1]
        for _ in range(2):
            self.interrupt(("before", key))
            self.assertNotIn(key, self.beta)
        release.publish()
        self.assertEqual(self.writes.count(self.archives[0]), 1)
        self.assertEqual(self.writes.count(key), 3)
        self.assertEqual(self.writes.count("create"), 1)

    def test_stale_resume(self):
        self.interrupt(self.archives[0])
        self.main = "c" * 40
        before = self.writes.copy()
        with self.assertRaisesRegex(RuntimeError, "Stale run"):
            release.publish()
        self.assertEqual(self.writes, before)

    def test_collision_before_filling_gap(self):
        self.interrupt(self.archives[0])
        self.beta[self.archives[-1]] = b"other build"
        before = self.writes.copy()
        with self.assertRaisesRegex(RuntimeError, "Conflicting blood archive"):
            release.publish()
        self.assertEqual(self.writes, before)
        self.assertEqual(self.beta[self.archives[-1]], b"other build")

    def test_reject_changed_tag_or_stable_bytes(self):
        self.interrupt(self.archives[0])
        before = self.writes.copy()
        with patch.object(self, "tag_sha", "b" * 40):
            with self.assertRaisesRegex(RuntimeError, "Unexpected stable"):
                release.publish()
        self.original[release.PAIR[0]] = b"wrong"
        with self.assertRaisesRegex(RuntimeError, "Stable download mismatch"):
            release.publish()
        self.assertEqual(self.writes, before)


if __name__ == "__main__":
    unittest.main()
