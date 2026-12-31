#!/usr/bin/env python3
"""Exercises the controlled Blood cache helper and its cleanup guarantees."""
from __future__ import annotations

import errno
import fcntl
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock

import blood_cache

SCRIPT = Path(__file__).with_name("blood_cache.py")
REVIEW = Path(__file__).with_name("reviewer-evidence.py")
FAKE_BLOOD = """#!/usr/bin/env python3
import os, sys, time
log = os.environ.get("FAKE_BLOOD_LOG")
if sys.argv[1:3] == ["cache", "prune"]:
    if log:
        with open(log, "a", encoding="utf-8") as out:
            out.write("start %d %s %s\\n" % (os.getpid(), " ".join(sys.argv[1:]), os.environ.get("BLOOD_CACHE_DIR", "")))
    time.sleep(float(os.environ.get("FAKE_PRUNE_SLEEP", "0")))
    if log:
        with open(log, "a", encoding="utf-8") as out:
            out.write("end %d\\n" % os.getpid())
    print('{"ok":true}')
    sys.exit(0)
sys.exit(0)
"""


def cli(*args: str, env: dict[str, str] | None = None, timeout: int = 20) -> subprocess.CompletedProcess:
    return subprocess.run(
        [sys.executable, "-B", str(SCRIPT), *args],
        env=env, text=True, capture_output=True, timeout=timeout,
    )


class CacheTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="threadlane-cache-test-")
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name).resolve()
        self.bin = self.root / "bin"
        self.bin.mkdir()
        self.blood = self.bin / "blood"
        self.blood.write_text(FAKE_BLOOD, encoding="utf-8")
        self.blood.chmod(0o700)
        self.log = self.root / "prune.log"
        self.env = dict(os.environ)
        self.env["PATH"] = f"{self.bin}{os.pathsep}{self.env.get('PATH', '')}"
        self.env["FAKE_BLOOD_LOG"] = str(self.log)
        for name in ("THREADLANE_VALIDATION_CACHE", "THREADLANE_BLOOD_MAX_GB", "BLOOD_CACHE_DIR",
                     "BLOOD_PKG_CACHE", "BLOOD_CACHE_MAX_GB", "THREADLANE_CACHE_ROOTS"):
            self.env.pop(name, None)

    def store(self, cache: Path, name: str, physical: Path | str, *, origin=json.dumps, payload: bytes = b"x" * 4096) -> Path:
        store = cache / "v1" / "ws" / name
        (store / "f47" / "k2").mkdir(parents=True, exist_ok=True)
        (store / "f47" / "k2" / "HEAD").write_bytes(payload)
        if callable(origin):
            text = origin({"version": 1, "kind": 0, "slot": None, "physical_path": str(physical)})
        else:
            text = origin
        (store / "origin").write_text(text, encoding="utf-8")
        return store

    def prune_events(self) -> list[str]:
        if not self.log.exists():
            return []
        return self.log.read_text(encoding="utf-8").splitlines()

    def test_owned_cache_env_and_exit_code(self):
        root = self.root / "owned"
        result = cli("run", "--root", str(root), "--", "sh", "-c",
                     'printf "%s\\n%s\\n%s\\n" "$BLOOD_CACHE_DIR" "$BLOOD_PKG_CACHE" "$BLOOD_CACHE_MAX_GB"',
                     env=self.env)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.splitlines(), [
            str(root / "blood"), str(root / "blood" / "v1" / "pkgs"), "4",
        ])
        self.assertTrue((root / blood_cache.MARKER).is_file())
        self.assertEqual(root.lstat().st_mode & 0o777, 0o700)
        events = self.prune_events()
        self.assertEqual(len(events), 2, events)
        self.assertIn("cache prune --max-gb 4", events[0])
        self.assertIn(str(root / "blood"), events[0])


    def test_scratch_db_dies_on_success_and_failure(self):
        root = self.root / "owned"
        self.blood.write_text("""#!/usr/bin/env python3
import os, sys
from pathlib import Path
if sys.argv[1:3] == ["cache", "prune"]:
    sys.exit(0)
assert sys.argv[1] == "--db", sys.argv
db = Path(sys.argv[2])
db.mkdir()
(db / "generated").write_text("compiler data")
print(db)
sys.exit(int(os.environ.get("SCRATCH_EXIT", "0")))
""", encoding="utf-8")
        for code in (0, 7):
            with self.subTest(code=code):
                env=dict(self.env, SCRATCH_EXIT=str(code))
                result=cli("run", "--root", str(root), "--scratch-db", "--", "blood", "test", env=env)
                self.assertEqual(result.returncode, code, result.stderr)
                db=Path(result.stdout.strip())
                self.assertEqual(db.parent.parent, root / "scratch")
                self.assertFalse(db.parent.exists())
        result=cli("run", "--root", str(root), "--scratch-db", "--", "blood", "--db", str(self.root / "unowned"), "test", env=self.env)
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse((self.root / "unowned").exists())

    def test_scratch_reap_preserves_active_and_unrecognized_entries(self):
        root=self.root / "owned"
        blood_cache.ensure_owned_root(root)
        scratch=root / "scratch"
        scratch.mkdir(mode=0o700)
        def make(name, unknown=False):
            p=scratch / name
            p.mkdir(mode=0o700)
            (p / blood_cache.SCRATCH_MARKER).write_text(blood_cache.SCRATCH_TEXT)
            (p / ".lease").touch()
            (p / "db").mkdir()
            (p / "db" / "generated").write_text("compiler data")
            if unknown:
                (p / "evidence.txt").write_text("keep")
            old=time.time()-blood_cache.SCRATCH_MAX_AGE-60
            os.utime(p, (old, old))
            return p
        dead=make("run-dead")
        active=make("run-active")
        unknown=make("run-unknown", True)
        with (active / ".lease").open("r+") as handle:
            fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
            result=cli("run", "--root", str(root), "--", "true", env=self.env)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertFalse(dead.exists())
            self.assertTrue((active / "db" / "generated").is_file())
            self.assertEqual((unknown / "evidence.txt").read_text(), "keep")

    def test_scratch_setup_failure_does_not_leave_orphans(self):
        root=self.root / "owned"
        blood_cache.ensure_owned_root(root)
        scratch=root / "scratch"
        real_open=os.open
        real_flock=fcntl.flock
        lease_fd=None

        def failing_open(path, *args, **kwargs):
            if Path(path).name==".lease":
                raise OSError("lease creation failed")
            return real_open(path, *args, **kwargs)

        def capture_lease(path, *args, **kwargs):
            nonlocal lease_fd
            fd=real_open(path,*args,**kwargs)
            if Path(path).name==".lease":
                lease_fd=fd
            return fd

        def failing_flock(fd,*args,**kwargs):
            if fd==lease_fd:
                raise OSError("lease locking failed")
            return real_flock(fd,*args,**kwargs)

        with mock.patch.object(Path,"write_text",side_effect=OSError("marker write failed")):
            with self.assertRaises(OSError):
                with blood_cache.scratch_database(root):
                    self.fail("setup must fail")
        self.assertEqual(list(scratch.iterdir()), [])
        with mock.patch.object(os,"open",side_effect=failing_open):
            with self.assertRaises(OSError):
                with blood_cache.scratch_database(root):
                    self.fail("setup must fail")
        self.assertEqual(list(scratch.iterdir()), [])
        with mock.patch.object(os,"open",side_effect=capture_lease), mock.patch.object(fcntl,"flock",side_effect=failing_flock):
            with self.assertRaises(OSError):
                with blood_cache.scratch_database(root):
                    self.fail("setup must fail")
        self.assertEqual(list(scratch.iterdir()), [])

    def test_interrupted_scratch_command_removes_database(self):
        root=self.root / "owned"
        evidence=self.root / "started"
        self.blood.write_text("""#!/usr/bin/env python3
import os, sys, time
from pathlib import Path
if sys.argv[1:3]==["cache","prune"]: sys.exit(0)
assert sys.argv[1]=="--db"
db=Path(sys.argv[2])
db.mkdir()
(db/"compiler-data").write_text("generated")
Path(os.environ["STARTED"]).write_text(str(db))
time.sleep(30)
""",encoding="utf-8")
        env=dict(self.env,STARTED=str(evidence))
        proc=subprocess.Popen([sys.executable,"-B",str(SCRIPT),"run","--root",str(root),"--scratch-db","--","blood","test"],env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        try:
            deadline=time.time()+8
            while not evidence.exists() and time.time()<deadline:
                time.sleep(.02)
            self.assertTrue(evidence.exists())
            db=Path(evidence.read_text())
            self.assertTrue((db/"compiler-data").is_file())
            proc.send_signal(signal.SIGTERM)
            proc.communicate(timeout=8)
            self.assertEqual(proc.returncode,143)
            self.assertFalse(db.parent.exists())
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.communicate()

    def test_scratch_lease_survives_killed_wrapper(self):
        root = self.root / "owned"
        evidence = self.root / "started"
        self.blood.write_text("""#!/usr/bin/env python3
import os, sys, time
from pathlib import Path
if sys.argv[1:3] == ["cache", "prune"]: sys.exit(0)
db = Path(sys.argv[2])
db.mkdir()
(db / "generated").write_text("compiler data")
evidence = Path(os.environ["STARTED"])
ready = evidence.with_suffix(".tmp")
ready.write_text(str(os.getpid()) + chr(10) + str(db))
ready.rename(evidence)
time.sleep(30)
""", encoding="utf-8")
        env = dict(self.env, STARTED=str(evidence))
        proc = subprocess.Popen(
            [sys.executable, "-B", str(SCRIPT), "run", "--root", str(root), "--scratch-db", "--", "blood", "test"],
            env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        child = None
        try:
            deadline = time.monotonic() + 8
            while not evidence.exists() and time.monotonic() < deadline:
                time.sleep(.02)
            self.assertTrue(evidence.exists())
            pid, db = evidence.read_text().splitlines()
            child = int(pid)
            run = Path(db).parent
            proc.kill()
            proc.wait(timeout=8)
            old = time.time() - blood_cache.SCRATCH_MAX_AGE - 60
            os.utime(run, (old, old))
            result = cli("run", "--root", str(root), "--", "true", env=env)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertTrue((Path(db) / "generated").is_file(), "live orphan kept its compiler lease")
            os.kill(child, signal.SIGTERM)
            with (run / ".lease").open("r+") as lease:
                deadline = time.monotonic() + 8
                while True:
                    try:
                        fcntl.flock(lease, fcntl.LOCK_EX | fcntl.LOCK_NB)
                        break
                    except BlockingIOError:
                        self.assertLess(time.monotonic(), deadline)
                        time.sleep(.02)
            child = None
            result = cli("run", "--root", str(root), "--", "true", env=env)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertFalse(run.exists(), "dead orphan may be reclaimed after lease closes")
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait(timeout=8)
            if child is not None:
                try: os.kill(child, signal.SIGKILL)
                except ProcessLookupError: pass

    def test_scratch_cleanup_waits_for_lingering_descendant(self):
        root = self.root / "owned"
        evidence = self.root / "descendant"
        self.blood.write_text("""#!/usr/bin/env python3
import os, subprocess, sys
from pathlib import Path
if sys.argv[1:3] == ["cache", "prune"]: sys.exit(0)
db = Path(sys.argv[2])
db.mkdir()
lease = (db.parent / ".lease").stat()
for fd in range(3, 128):
    try: st = os.fstat(fd)
    except OSError: continue
    if (st.st_dev, st.st_ino) == (lease.st_dev, lease.st_ino):
        child = subprocess.Popen([sys.executable, "-c", "import time;time.sleep(30)"],
            pass_fds=(fd,), stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL)
        Path(os.environ["DESCENDANT"]).write_text(str(child.pid) + chr(10) + str(db))
        sys.exit(0)
sys.exit(9)
""", encoding="utf-8")
        env = dict(self.env, DESCENDANT=str(evidence))
        child = None
        try:
            result = cli("run", "--root", str(root), "--scratch-db", "--", "blood", "test", env=env)
            self.assertEqual(result.returncode, 0, result.stderr)
            pid, db = evidence.read_text().splitlines()
            child = int(pid)
            run = Path(db).parent
            self.assertTrue(run.exists(), "successful compiler return must not remove a descendant's live store")
            old = time.time() - blood_cache.SCRATCH_MAX_AGE - 60
            os.utime(run, (old, old))
            result = cli("run", "--root", str(root), "--", "true", env=env)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertTrue(run.exists())
            os.kill(child, signal.SIGTERM)
            with (run / ".lease").open("r+") as lease:
                deadline = time.monotonic() + 8
                while True:
                    try:
                        fcntl.flock(lease, fcntl.LOCK_EX | fcntl.LOCK_NB)
                        break
                    except BlockingIOError:
                        self.assertLess(time.monotonic(), deadline)
                        time.sleep(.02)
            child = None
            result = cli("run", "--root", str(root), "--", "true", env=env)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertFalse(run.exists())
        finally:
            if child is not None:
                try: os.kill(child, signal.SIGKILL)
                except ProcessLookupError: pass

    def test_failure_evidence_and_exit_are_preserved(self):
        root = self.root / "owned"
        evidence = self.root / "evidence.txt"
        result = cli("run", "--root", str(root), "--", "sh", "-c",
                     f'printf "failed\\n" > "{evidence}"; exit 7', env=self.env)
        self.assertEqual(result.returncode, 7)
        self.assertEqual(evidence.read_text(encoding="utf-8"), "failed\n")
        self.assertEqual(len(self.prune_events()), 2)
        self.assertTrue((root / blood_cache.MARKER).is_file())

    def test_interrupted_run_still_maintains_cache(self):
        root = self.root / "owned"
        ready = self.root / "ready"
        proc = subprocess.Popen(
            [sys.executable, "-B", str(SCRIPT), "run", "--root", str(root), "--",
             "sh", "-c", f'echo $$ > "{ready}"; exec sleep 30'],
            env=self.env, text=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        try:
            deadline = time.monotonic() + 10
            while not ready.exists() and time.monotonic() < deadline:
                if proc.poll() is not None:
                    self.fail("run exited before the fixture started")
                time.sleep(0.02)
            self.assertTrue(ready.exists())
            proc.send_signal(signal.SIGTERM)
            proc.wait(timeout=10)
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()
        self.assertEqual(proc.returncode, 128 + signal.SIGTERM)
        self.assertEqual(len(self.prune_events()), 2)
        self.assertTrue((root / blood_cache.MARKER).is_file())

    def test_concurrent_runs_share_cache_and_serialize_maintenance(self):
        root = self.root / "owned"
        ready = self.root / "ready"
        ready.mkdir()
        build = self.root / "build.log"
        env = dict(self.env, FAKE_PRUNE_SLEEP="0.25")
        commands = []
        for name, other in (("a", "b"), ("b", "a")):
            shell = (f'touch "{ready / name}"; '
                     f'for i in $(seq 1 250); do [ -e "{ready / other}" ] && break; sleep 0.02; done; '
                     f'[ -e "{ready / other}" ] || exit 9; '
                     f'echo {name} >> "{build}"')
            commands.append(subprocess.Popen(
                [sys.executable, "-B", str(SCRIPT), "run", "--root", str(root), "--", "sh", "-c", shell],
                env=env, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            ))
        for proc in commands:
            out, err = proc.communicate(timeout=20)
            self.assertEqual(proc.returncode, 0, (out, err))
        self.assertEqual(sorted(build.read_text().splitlines()), ["a", "b"])
        events = self.prune_events()
        self.assertEqual(len(events), 4, events)
        self.assertTrue(events[0].startswith("start ") and events[1].startswith("end "))
        self.assertTrue(events[2].startswith("start ") and events[3].startswith("end "))
        self.assertNotEqual(events[0].split()[1], events[2].split()[1])

    def test_cleanup_only_removes_verified_dead_stores_under_allowed_roots(self):
        root = self.root / "owned"
        cache = Path(cli("path", "--root", str(root), "--owned", env=self.env).stdout.strip())
        allow = self.root / "worktrees"
        outside = self.root / "outside"
        (allow / "live").mkdir(parents=True)
        (allow / "live" / ".gitignore").write_text("ignored\n", encoding="utf-8")
        (allow / "live" / "ignored").write_text("user data\n", encoding="utf-8")
        outside.mkdir()
        dead = self.store(cache, "1" * 32, allow / "gone")
        live = self.store(cache, "2" * 32, allow / "live")
        other = self.store(cache, "3" * 32, outside / "gone")
        malformed = self.store(cache, "4" * 32, allow / "bad", origin="not json")
        busy = self.store(cache, "5" * 32, allow / "busy")
        target = outside / "keep"
        target.mkdir()
        (target / "keep.txt").write_text("keep", encoding="utf-8")
        link = cache / "v1" / "ws" / ("6" * 32)
        link.symlink_to(target, target_is_directory=True)
        unknown_file = cache / "notes.txt"
        unknown_file.write_text("unknown", encoding="utf-8")
        unknown_ws = cache / "v1" / "ws" / "not-a-store"
        unknown_ws.mkdir()
        (root / "unrelated").write_text("user data", encoding="utf-8")

        locks = cache / "v1" / "locks"
        locks.mkdir(mode=0o700, parents=True, exist_ok=True)
        os.chmod(locks, 0o700)
        busy_fd = os.open(locks / f"{'5' * 32}.lock", os.O_RDWR | os.O_CREAT, 0o644)
        try:
            fcntl.flock(busy_fd, fcntl.LOCK_EX)
            dry = cli("clean-abandoned", "--root", str(root), "--allow-root", str(allow), "--dry-run", "--json", env=self.env)
            self.assertEqual(dry.returncode, 0, dry.stderr)
            report = json.loads(dry.stdout)
            self.assertTrue(report["dry_run"])
            self.assertEqual(report["removed"], 1)
            self.assertEqual(report["busy"], 1)
            self.assertTrue(dead.is_dir() and busy.is_dir() and live.is_dir())
            actual = cli("clean-abandoned", "--root", str(root), "--allow-root", str(allow), "--json", env=self.env)
            self.assertEqual(actual.returncode, 0, actual.stderr)
            report = json.loads(actual.stdout)
            self.assertEqual(report["removed"], 1)
            self.assertEqual(report["busy"], 1)
            self.assertEqual(report["removed_stores"], ["1" * 32])
            self.assertFalse(dead.exists())
            self.assertTrue(busy.is_dir(), "an active store lock must protect the store")
        finally:
            fcntl.flock(busy_fd, fcntl.LOCK_UN)
            os.close(busy_fd)
        again = cli("clean-abandoned", "--root", str(root), "--allow-root", str(allow), "--json", env=self.env)
        self.assertEqual(again.returncode, 0, again.stderr)
        report = json.loads(again.stdout)
        self.assertEqual(report["removed"], 1)
        self.assertEqual(report["removed_stores"], ["5" * 32])
        self.assertFalse(busy.exists())
        for path in (live, other, malformed, link, unknown_file, unknown_ws, target / "keep.txt", root / "unrelated"):
            self.assertTrue(path.exists() or path.is_symlink(), path)
        self.assertEqual((target / "keep.txt").read_text(encoding="utf-8"), "keep")
        self.assertEqual((root / "unrelated").read_text(encoding="utf-8"), "user data")
        self.assertEqual((allow / "live" / "ignored").read_text(encoding="utf-8"), "user data\n")


    def test_observed_compiler_store_layout_stays_narrow(self):
        root = self.root / "owned"
        cache = Path(cli("path", "--root", str(root), "--owned", env=self.env).stdout.strip())
        allow = self.root / "worktrees"
        allow.mkdir()
        valid = self.store(cache, "1" * 32, allow / "gone")
        unknown = self.store(cache, "2" * 32, allow / "unknown")
        h = "a" * 64
        files = (
            "k2-cache/accepted-catalog", "k2-cache/HEAD", "k2-cache/cache.lock",
            "k2-cache/checkout.index", "k2-cache/checkout.pack", "k2-cache/intern.a",
            "k2-cache/memo.a", "k2-cache/sites", "k2-cache/spare/intern.pack",
            "k2-cache/spare/memo.pack", "k2-cache/selected-build/HEAD",
            f"k2-cache/selected-build/close-cache/b-{h}.bin",
            "k2-tests/cohort/HEAD", f"k2-objects/object_receipt/{h}.glueset",
            f"k2-objects/dev-arm64/streams/{h}.k2.receipt",
            f"k2-objects/dev-provider/{h}/libblood_rt_dev.dylib",
            f"k2-objects/dev-provider/{h}/receipt",
            f"k2-objects/dev-provider/{h}.jobs.lock",
            f"k2-objects/dev-provider/objects/{h}.o.digest",
            f"k2-runs/{h}", "k2-runs/revocation.lock",
            f"k2-verdicts/aa/{h}",
        )
        for store in (valid, unknown):
            for name in files:
                path = store / "f47" / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text("generated")
        # A lookalike filename or unrelated user file anywhere still protects
        # the entire store, even inside the newly recognized generated paths.
        unrecognized = unknown / "f47/k2-objects/dev-provider/objects/notes.txt"
        unrecognized.write_text("keep user evidence")
        self.assertTrue(blood_cache._store_layout_known(valid))
        self.assertFalse(blood_cache._store_layout_known(unknown))
        self.assertFalse(blood_cache._allowed_child(
            ("f47", "k2-verdicts", "bb"), h, False))
        self.assertFalse(blood_cache._allowed_child(
            ("f47", "k2-objects", "dev-arm64", "streams"), h + ".json", False))
        report = blood_cache.cleanup_abandoned(cache, [allow], dry_run=False)
        self.assertEqual(report["removed_stores"], ["1" * 32])
        self.assertFalse(valid.exists())
        self.assertEqual(unrecognized.read_text(), "keep user evidence")
        self.assertTrue(unknown.is_dir())

    def test_cleanup_fails_closed_on_missing_unavailable_or_symlink_roots(self):
        root = self.root / "owned"
        cache = Path(cli("path", "--root", str(root), "--owned", env=self.env).stdout.strip())
        allow = self.root / "worktrees"
        outside = self.root / "outside"
        allow.mkdir()
        outside.mkdir()
        dead = self.store(cache, "a" * 32, allow / "gone")
        (allow / "escape").symlink_to(outside, target_is_directory=True)
        escaped = self.store(cache, "b" * 32, allow / "escape" / "T-dead" / "blood")

        missing = cli("clean-abandoned", "--root", str(root), "--allow-root",
                      str(self.root / "missing-root"), "--json", env=self.env)
        self.assertEqual(missing.returncode, 2)
        self.assertTrue(dead.is_dir() and escaped.is_dir())

        link_root = self.root / "allow-link"
        link_root.symlink_to(allow, target_is_directory=True)
        linked = cli("clean-abandoned", "--root", str(root), "--allow-root",
                     str(link_root), "--json", env=self.env)
        self.assertEqual(linked.returncode, 2)
        self.assertTrue(dead.is_dir() and escaped.is_dir())

        real_lstat = blood_cache._lstat

        def fail_root(path):
            if os.fspath(path) == str(allow):
                raise PermissionError(errno.EACCES, "denied", str(path))
            return real_lstat(path)

        with mock.patch.object(blood_cache, "_lstat", side_effect=fail_root):
            with self.assertRaises(blood_cache.CacheError):
                blood_cache.cleanup_abandoned(cache, [allow], False)
        self.assertTrue(dead.is_dir() and escaped.is_dir())

        result = cli("clean-abandoned", "--root", str(root), "--allow-root", str(allow),
                     "--json", env=self.env)
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(result.stdout)
        self.assertEqual(report["removed"], 1)
        self.assertEqual(report["removed_stores"], ["a" * 32])
        self.assertFalse(dead.exists())
        self.assertTrue(escaped.is_dir(), "a symlink escaping the allowed root must not be treated as dead")

    def test_cleanup_fails_closed_on_permission_and_eio_probe_errors(self):
        root = self.root / "owned"
        cache = Path(cli("path", "--root", str(root), "--owned", env=self.env).stdout.strip())
        allow = self.root / "worktrees"
        allow.mkdir()
        denied = self.store(cache, "c" * 32, allow / "denied")
        io_error = self.store(cache, "d" * 32, allow / "io-error")
        bad_origin = self.store(cache, "e" * 32, allow / "origin-denied")
        real_lstat = blood_cache._lstat

        def fail_probe(path):
            text = os.fspath(path)
            if text in (str(allow / "denied"), os.path.realpath(allow / "denied")):
                raise PermissionError(errno.EACCES, "denied", text)
            if text in (str(allow / "io-error"), os.path.realpath(allow / "io-error")):
                raise OSError(errno.EIO, "I/O error", text)
            if text == str(bad_origin / "origin"):
                raise PermissionError(errno.EACCES, "denied", text)
            return real_lstat(path)

        with mock.patch.object(blood_cache, "_lstat", side_effect=fail_probe):
            report = blood_cache.cleanup_abandoned(cache, [allow], False)
        self.assertEqual(report["removed"], 0)
        self.assertEqual(report["kept"], 3)
        self.assertTrue(denied.is_dir() and io_error.is_dir() and bad_origin.is_dir())

    def test_cleanup_revalidates_under_store_lock_and_rejects_symlinked_cache_parents(self):
        root = self.root / "owned"
        cache = Path(cli("path", "--root", str(root), "--owned", env=self.env).stdout.strip())
        allow = self.root / "worktrees"
        allow.mkdir()
        race_path = allow / "race" / "blood"
        race = self.store(cache, "f" * 32, race_path)
        real_try = blood_cache.try_store_lock

        def activate(cache_arg, name):
            if name == "f" * 32:
                race_path.mkdir(parents=True)
            return real_try(cache_arg, name)

        with mock.patch.object(blood_cache, "try_store_lock", side_effect=activate):
            report = blood_cache.cleanup_abandoned(cache, [allow], False)
        self.assertEqual(report["removed"], 0)
        self.assertEqual(report["kept"], 1)
        self.assertTrue(race.is_dir())

        outside = self.root / "outside"
        outside.mkdir()
        (outside / "keep").write_text("keep", encoding="utf-8")
        for parent, expected_error in (("v1", "v1"), ("ws", "ws"), ("locks", "locks")):
            legacy = self.root / f"legacy-{parent}"
            legacy.mkdir(mode=0o700)
            if parent == "v1":
                (legacy / "v1").symlink_to(outside, target_is_directory=True)
            else:
                (legacy / "v1" / "ws").mkdir(parents=True)
                if parent == "ws":
                    (legacy / "v1" / "ws").rmdir()
                    (legacy / "v1" / "ws").symlink_to(outside, target_is_directory=True)
                else:
                    self.store(legacy, "9" * 32, allow / "gone-parent")
                    (legacy / "v1" / "locks").symlink_to(outside, target_is_directory=True)
            with self.assertRaises(blood_cache.CacheError, msg=expected_error):
                blood_cache.cleanup_abandoned(legacy, [allow], False)
            self.assertEqual((outside / "keep").read_text(encoding="utf-8"), "keep")
        self.assertFalse((outside / "keep").is_symlink())

    def test_cleanup_keeps_unknown_origin_and_store_data(self):
        root = self.root / "owned"
        cache = Path(cli("path", "--root", str(root), "--owned", env=self.env).stdout.strip())
        allow = self.root / "worktrees"
        allow.mkdir()
        unknown_origin = self.store(cache, "7" * 32, allow / "gone", origin="not json")
        wrong_kind = self.store(cache, "8" * 32, allow / "gone", origin=lambda d: json.dumps(dict(d, kind=1)))
        user_note = cache / "v1" / "ws" / "user-note"
        user_note.write_text("keep", encoding="utf-8")
        result = cli("clean-abandoned", "--root", str(root), "--allow-root", str(allow),
                     "--json", env=self.env)
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(result.stdout)
        self.assertEqual(report["removed"], 0)
        self.assertTrue(unknown_origin.is_dir() and wrong_kind.is_dir())
        self.assertEqual(user_note.read_text(encoding="utf-8"), "keep")


    def test_cleanup_preserves_unexpected_files_and_store_in_quarantine(self):
        root = self.root / "owned"
        cache = Path(cli("path", "--root", str(root), "--owned", env=self.env).stdout.strip())
        allow = self.root / "worktrees"
        allow.mkdir()
        clean = self.store(cache, "1" * 32, allow / "gone-clean")
        root_note = self.store(cache, "2" * 32, allow / "gone-root")
        (root_note / "user-note.txt").write_text("keep root note\n", encoding="utf-8")
        nested_note = self.store(cache, "3" * 32, allow / "gone-nested")
        (nested_note / "f47" / "user-note.txt").write_text("keep nested note\n", encoding="utf-8")
        (nested_note / "f47" / "k2-cache").mkdir(exist_ok=True)
        (nested_note / "f47" / "k2-cache" / "user-note.lock").write_text("keep note\n", encoding="utf-8")
        unknown_dir = self.store(cache, "4" * 32, allow / "gone-dir")
        (unknown_dir / "f47" / "user-dir").mkdir()
        (unknown_dir / "f47" / "user-dir" / "data").write_text("keep dir\n", encoding="utf-8")
        result = cli("clean-abandoned", "--root", str(root), "--allow-root", str(allow),
                     "--json", env=self.env)
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(result.stdout)
        self.assertEqual(report["removed"], 1)
        self.assertEqual(report["removed_stores"], ["1" * 32])
        self.assertEqual(report["kept"], 3)
        self.assertEqual(report["quarantined_stores"], [])
        self.assertFalse(clean.exists())
        for store, relative, expected in (
            (root_note, "user-note.txt", "keep root note\n"),
            (nested_note, "f47/user-note.txt", "keep nested note\n"),
            (unknown_dir, "f47/user-dir/data", "keep dir\n"),
        ):
            self.assertTrue((store / relative).is_file())
            self.assertEqual((store / relative).read_text(encoding="utf-8"), expected)
        quarantine = cache / blood_cache.QUARANTINE_NAME
        self.assertFalse(quarantine.exists() and any(quarantine.iterdir()))

    def test_cleanup_preserves_concurrently_replaced_store(self):
        for replace_late in (False, True):
            with self.subTest(replace_late=replace_late):
                root = self.root / f"owned-{replace_late}"
                cache = Path(cli("path", "--root", str(root), "--owned", env=self.env).stdout.strip())
                allow = self.root / f"worktrees-{replace_late}"
                allow.mkdir()
                name = "5" * 32
                physical = allow / "gone"
                store = self.store(cache, name, physical)
                backup = self.root / f"original-{replace_late}"

                if replace_late:
                    real_make_dir = blood_cache._make_dir

                    def swap_before_rename(path, label, private=True):
                        if getattr(path, "name", "") == blood_cache.QUARANTINE_NAME:
                            os.rename(store, backup)
                            self.store(cache, name, physical, payload=b"replacement")
                            blood_cache._make_dir = real_make_dir
                        return real_make_dir(path, label, private=private)

                    patcher = mock.patch.object(blood_cache, "_make_dir", side_effect=swap_before_rename)
                else:
                    real_try = blood_cache.try_store_lock

                    def swap_before_lock(cache_arg, lock_name):
                        if lock_name == name:
                            os.rename(store, backup)
                            self.store(cache, name, physical, payload=b"replacement")
                            blood_cache.try_store_lock = real_try
                        return real_try(cache_arg, lock_name)

                    patcher = mock.patch.object(blood_cache, "try_store_lock", side_effect=swap_before_lock)

                with patcher:
                    report = blood_cache.cleanup_abandoned(cache, [allow], False)
                self.assertEqual(report["removed"], 0)
                self.assertEqual(report["kept"], 1)
                self.assertEqual(report["quarantined_stores"], [])
                self.assertTrue(store.is_dir())
                self.assertEqual((store / "f47" / "k2" / "HEAD").read_bytes(), b"replacement")
                self.assertTrue(backup.is_dir())
                quarantine = cache / blood_cache.QUARANTINE_NAME
                self.assertFalse(quarantine.exists() and any(quarantine.iterdir()))

    def test_cleanup_preserves_file_added_after_validation(self):
        root = self.root / "owned-race"
        cache = Path(cli("path", "--root", str(root), "--owned", env=self.env).stdout.strip())
        allow = self.root / "worktrees-race"
        allow.mkdir()
        name = "6" * 32
        store = self.store(cache, name, allow / "gone")
        real_make_dir = blood_cache._make_dir

        def add_note_during_removal(path, label, private=True):
            if getattr(path, "name", "") == blood_cache.QUARANTINE_NAME:
                (store / "user-note.txt").write_text("late note\n", encoding="utf-8")
            return real_make_dir(path, label, private=private)

        with mock.patch.object(blood_cache, "_make_dir", side_effect=add_note_during_removal):
            report = blood_cache.cleanup_abandoned(cache, [allow], False)
        self.assertEqual(report["removed"], 0)
        self.assertEqual(report["kept"], 1)
        self.assertEqual(report["quarantined_stores"], [])
        self.assertTrue(store.is_dir())
        self.assertEqual((store / "user-note.txt").read_text(encoding="utf-8"), "late note\n")
        quarantine = cache / blood_cache.QUARANTINE_NAME
        self.assertFalse(quarantine.exists() and any(quarantine.iterdir()))

    def test_cleanup_requires_allow_root_and_respects_ownership_marker(self):
        root = self.root / "owned"
        cache = Path(cli("path", "--root", str(root), "--owned", env=self.env).stdout.strip())
        dead = self.store(cache, "a" * 32, self.root / "worktrees" / "gone")
        missing = cli("clean-abandoned", "--root", str(root), "--json", env=self.env)
        self.assertEqual(missing.returncode, 2)
        self.assertTrue(dead.is_dir())
        root_slash = cli("clean-abandoned", "--root", str(root), "--allow-root", "/", "--json", env=self.env)
        self.assertEqual(root_slash.returncode, 2)
        self.assertTrue(dead.is_dir())

        unowned = self.root / "unmarked"
        unowned.mkdir()
        (unowned / "user.txt").write_text("keep", encoding="utf-8")
        refused = cli("path", "--root", str(unowned), env=self.env)
        self.assertEqual(refused.returncode, 2)
        self.assertFalse((unowned / blood_cache.MARKER).exists())
        self.assertEqual((unowned / "user.txt").read_text(encoding="utf-8"), "keep")

    def test_explicit_legacy_cache_cleanup_is_explicit_and_locked(self):
        legacy = self.root / "legacy-cache"
        allow = self.root / "worktrees"
        allow.mkdir()
        (legacy / "v1" / "ws").mkdir(parents=True)
        os.chmod(legacy, 0o700)
        dead = self.store(legacy, "b" * 32, allow / "gone")
        result = cli("clean-abandoned", "--cache", str(legacy), "--allow-root", str(allow), "--json", env=self.env)
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(result.stdout)
        self.assertEqual(report["removed"], 1)
        self.assertFalse(dead.exists())
        self.assertFalse((legacy / blood_cache.MARKER).exists())

    def test_ambient_cache_dir_is_honored_without_marker(self):
        external = self.root / "external"
        external.mkdir()
        os.chmod(external, 0o700)
        env = dict(self.env, BLOOD_CACHE_DIR=str(external))
        result = cli("run", "--", "sh", "-c", 'printf "%s\\n" "$BLOOD_CACHE_DIR"', env=env)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.strip(), str(external))
        self.assertFalse(self.prune_events())
        self.assertFalse((external / blood_cache.MARKER).exists())

    def test_reviewer_evidence_uses_controlled_cache_and_keeps_failure_output(self):
        def git(cwd, *args):
            return subprocess.check_output(["git", "-C", str(cwd), *args], text=True).strip()

        base = self.root / "base"
        head = self.root / "head"
        for repo in (base, head):
            (repo / "blood").mkdir(parents=True)
            (repo / "blood" / "package.blood").write_text('Package { name: "fixture" }\n', encoding="utf-8")
            git(repo, "init", "-q", "-b", "main")
            git(repo, "config", "user.name", "Fixture")
            git(repo, "config", "user.email", "fixture@example.test")
            git(repo, "add", ".")
            git(repo, "commit", "-qm", "base")
        (head / "blood" / "extra.blood").write_text("namespace fixture\n", encoding="utf-8")
        git(head, "add", ".")
        git(head, "commit", "-qm", "head")
        fake = self.root / "review-blood"
        fake.write_text("""#!/usr/bin/env python3
import os, sys
if "--version" in sys.argv[1:]:
    print("blood fake 0.0.27")
    sys.exit(0)
if "test" in sys.argv[1:]:
    print("BLOOD_CACHE_DIR=" + os.environ.get("BLOOD_CACHE_DIR", ""))
    print("fixture failure")
    sys.stderr.write("failed on purpose\\n")
    sys.exit(1)
sys.exit(2)
""", encoding="utf-8")
        fake.chmod(0o700)
        cache_root = self.root / "evidence-cache"
        out = self.root / "evidence"
        env = dict(self.env, THREADLANE_VALIDATION_CACHE=str(cache_root))
        result = subprocess.run(
            [sys.executable, "-B", str(REVIEW), "--base", str(base), "--head", str(head),
             "--blood", str(fake), "--out", str(out)],
            env=env, text=True, capture_output=True, timeout=30,
        )
        self.assertEqual(result.returncode, 1, (result.stdout, result.stderr))
        summary = json.loads((out / "summary.json").read_text(encoding="utf-8"))
        self.assertEqual(summary["results"]["base"]["exit"], 1)
        self.assertEqual(summary["results"]["head"]["exit"], 1)
        for role in ("base", "head"):
            stdout = (out / f"{role}.stdout").read_text(encoding="utf-8")
            self.assertIn(str(cache_root / "blood"), stdout)
            self.assertIn("fixture failure", stdout)
            self.assertIn("failed on purpose", (out / f"{role}.stderr").read_text(encoding="utf-8"))
            self.assertEqual(git(base if role == "base" else head, "status", "--porcelain"), "")
        self.assertTrue((cache_root / blood_cache.MARKER).is_file())


class RootReplacement(unittest.TestCase):
    def test_replaced_allowed_root_is_unknown_not_abandoned(self):
        with tempfile.TemporaryDirectory(prefix="threadlane-root-replacement-") as tmp:
            base=Path(tmp)
            cache=base/"cache"; cache.mkdir(mode=0o700)
            root=base/"worktrees"; root.mkdir()
            physical=root/"live"/"blood"; physical.mkdir(parents=True)
            (physical/"source").write_text("live workspace")
            store=cache/"v1"/"ws"/("a"*32); store.mkdir(parents=True)
            (store/"origin").write_text(json.dumps({"version":1,"kind":0,"slot":None,"physical_path":str(physical)}))
            (store/"blob").write_bytes(b"x"*4096)
            old=root.stat()
            moved=base/"disconnected-mount"
            real=blood_cache._store_eligible
            switched=False
            def after_validation(store_arg, roots):
                nonlocal switched
                if not switched:
                    root.rename(moved)
                    root.mkdir()
                    switched=True
                    self.assertNotEqual((old.st_dev,old.st_ino),(root.stat().st_dev,root.stat().st_ino))
                return real(store_arg,roots)
            with mock.patch.object(blood_cache,"_store_eligible",side_effect=after_validation):
                report=blood_cache.cleanup_abandoned(cache,[root],dry_run=True)
            self.assertTrue((moved/"live"/"blood"/"source").is_file())
            self.assertTrue(store.is_dir()) # dry-run, no deletion
            print(report)
            self.assertEqual(report["removed"],0,"replaced root is not proof workspace was abandoned")
    def test_automatic_cleanup_requires_prior_live_origin_and_stable_root(self):
        with tempfile.TemporaryDirectory(prefix="threadlane-origin-witness-") as tmp:
            base=Path(tmp); cache=base/"cache"; cache.mkdir(mode=0o700)
            root=base/"worktrees"; root.mkdir()
            def store(name, physical):
                path=cache/"v1"/"ws"/(name*32); path.mkdir(parents=True)
                (path/"origin").write_text(json.dumps({"version":1,"kind":0,"slot":None,"physical_path":str(physical)}))
                return path
            unseen=store("a",root/"already-missing")
            live=root/"live";live.mkdir(); witnessed=store("b",live)
            second=root/"second";second.mkdir(); replaced=store("c",second)
            report=blood_cache.cleanup_abandoned(cache,[root],dry_run=True,verified_only=True)
            self.assertEqual(report["removed"],0)
            self.assertFalse((cache/".threadlane-origin-witnesses.json").exists())
            report=blood_cache.cleanup_abandoned(cache,[root],dry_run=False,verified_only=True)
            self.assertEqual(report["removed"],0)
            live.rmdir()
            report=blood_cache.cleanup_abandoned(cache,[root],dry_run=False,verified_only=True)
            self.assertEqual(report["removed_stores"],["b"*32]);self.assertFalse(witnessed.exists());self.assertTrue(unseen.exists())
            root.rename(base/"disconnected");root.mkdir()
            report=blood_cache.cleanup_abandoned(cache,[root],dry_run=False,verified_only=True)
            self.assertEqual(report["removed"],0);self.assertTrue(replaced.exists());self.assertTrue((base/"disconnected"/"second").exists())
            # Untrusted/malformed metadata never turns into an authority to delete.
            (cache/".threadlane-origin-witnesses.json").write_text("not json")
            with self.assertRaises(blood_cache.CacheError):
                blood_cache.cleanup_abandoned(cache,[root],dry_run=False,verified_only=True)
            self.assertTrue(unseen.exists() and replaced.exists())

if __name__ == "__main__":
    unittest.main()
