#!/usr/bin/env python3
"""Own, bound, and safely reclaim Threadlane's validation compiler cache.

Builds and tests share a content-addressed cache, but repeated checkouts must
not leave unbounded compiler stores behind.  The default cache lives in the
user's cache folder, never in a checkout or /tmp.  Only an explicit cache or
the marked validation container is touched; abandoned-store cleanup removes
only Blood workspace stores whose origin checkout is gone and under a caller-
approved root.  Worktrees, logs, patches, credentials and unknown files are
never swept.
"""
from __future__ import annotations

import argparse
from contextlib import contextmanager
import fcntl
import json
import os
from pathlib import Path
import re
import shutil
import signal
import stat
import subprocess
import sys

MARKER = ".threadlane-owned"
MARKER_TEXT = "threadlane validation cache v1\n"
CACHE_NAME = "blood"
DEFAULT_MAX_GB = 4
STORE_NAME = re.compile(r"^[0-9a-f]{32}$")
ORIGIN_LIMIT = 65536


class CacheError(RuntimeError):
    pass


def repo_root() -> Path:
    return Path(__file__).resolve().parent.parent


def cache_container() -> Path:
    override = os.environ.get("THREADLANE_VALIDATION_CACHE")
    if override:
        return Path(override).expanduser()
    home = Path(os.environ.get("HOME") or Path.home()).expanduser()
    if sys.platform == "darwin":
        return home / "Library" / "Caches" / "threadlane-blood" / "validation"
    base = os.environ.get("XDG_CACHE_HOME")
    cache_home = Path(base).expanduser() if base else home / ".cache"
    return cache_home / "threadlane-blood" / "validation"


def absolute(value: os.PathLike[str] | str) -> Path:
    path = Path(value).expanduser()
    if not path.is_absolute():
        path = Path.cwd() / path
    return path


def _read_small_regular(path: Path, limit: int = 4096) -> str:
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC)
    try:
        st = os.fstat(fd)
        if not stat.S_ISREG(st.st_mode) or st.st_uid != os.getuid():
            raise CacheError(f"refusing non-owned file {path}")
        if st.st_size > limit:
            raise CacheError(f"refusing oversized file {path}")
        data = os.read(fd, limit + 1)
    finally:
        os.close(fd)
    if len(data) > limit:
        raise CacheError(f"refusing oversized file {path}")
    return data.decode("utf-8", "strict")


def _make_dir(path: Path, label: str, private: bool = True) -> None:
    try:
        path.mkdir(mode=0o700)
        os.chmod(path, 0o700)
    except FileExistsError:
        pass
    st = os.lstat(path)
    if not stat.S_ISDIR(st.st_mode) or st.st_uid != os.getuid():
        raise CacheError(f"{label} is not an owned directory: {path}")
    if st.st_mode & (0o077 if private else 0o022):
        raise CacheError(f"{label} must not be writable by group or others: {path}")


def ensure_owned_root(root: os.PathLike[str] | str) -> tuple[Path, Path]:
    root = absolute(root)
    if root.is_symlink():
        raise CacheError(f"cache root must not be a symlink: {root}")
    resolved = root.resolve(strict=False)
    checkout = repo_root()
    try:
        if os.path.commonpath([str(resolved), str(checkout)]) == str(checkout):
            raise CacheError(f"validation cache must be outside the checkout: {resolved}")
    except ValueError:
        pass
    if not resolved.exists():
        resolved.mkdir(mode=0o700, parents=True)
        os.chmod(resolved, 0o700)
    st = os.lstat(resolved)
    if not stat.S_ISDIR(st.st_mode) or st.st_uid != os.getuid():
        raise CacheError(f"cache root is not an owned directory: {resolved}")
    if st.st_mode & 0o077:
        raise CacheError(f"cache root must have mode 0700: {resolved}")
    marker = resolved / MARKER
    if not marker.exists() and not marker.is_symlink():
        if any(resolved.iterdir()):
            if not marker.exists() and not marker.is_symlink():
                raise CacheError(
                    f"refusing unmarked non-empty cache directory: {resolved}")
        try:
            fd = os.open(marker, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW | os.O_CLOEXEC, 0o600)
        except FileExistsError:
            pass
        else:
            try:
                os.write(fd, MARKER_TEXT.encode())
            finally:
                os.close(fd)
    mst = os.lstat(marker)
    if not stat.S_ISREG(mst.st_mode) or mst.st_uid != os.getuid():
        raise CacheError(f"cache marker is not an owned file: {marker}")
    if _read_small_regular(marker) != MARKER_TEXT:
        raise CacheError(f"cache marker is not Threadlane's: {marker}")
    cache = resolved / CACHE_NAME
    _make_dir(cache, "compiler cache")
    return resolved, cache


def external_cache(path: os.PathLike[str] | str) -> Path:
    cache = absolute(path)
    if cache.is_symlink():
        raise CacheError(f"cache must not be a symlink: {cache}")
    cache = cache.resolve(strict=False)
    try:
        st = os.lstat(cache)
    except OSError as err:
        raise CacheError(f"cache is not readable: {cache}: {err}") from err
    if not stat.S_ISDIR(st.st_mode) or st.st_uid != os.getuid():
        raise CacheError(f"cache is not an owned directory: {cache}")
    if st.st_mode & 0o022:
        raise CacheError(f"cache must not be writable by group or others: {cache}")
    return cache


@contextmanager
def exclusive_lock(path: Path, mode: int = 0o600):
    fd = os.open(path, os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW | os.O_CLOEXEC, mode)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
        yield
    finally:
        try:
            fcntl.flock(fd, fcntl.LOCK_UN)
        finally:
            os.close(fd)


def try_store_lock(cache: Path, name: str):
    locks = cache / "v1" / "locks"
    _make_dir(locks, "cache lock directory", private=False)
    fd = os.open(locks / f"{name}.lock",
                 os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW | os.O_CLOEXEC, 0o644)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        os.close(fd)
        return None
    return fd


def _close_store_lock(fd: int | None) -> None:
    if fd is None:
        return
    try:
        fcntl.flock(fd, fcntl.LOCK_UN)
    finally:
        os.close(fd)


def _under(path: str, roots: tuple[str, ...]) -> bool:
    for root in roots:
        try:
            if path != root and os.path.commonpath([path, root]) == root:
                return True
        except ValueError:
            continue
    return False


def _tree_bytes(path: Path) -> int:
    total = 0
    for base, dirs, files in os.walk(path, followlinks=False):
        for name in dirs + files:
            try:
                st = os.lstat(os.path.join(base, name))
            except OSError:
                continue
            if not stat.S_ISDIR(st.st_mode):
                total += st.st_blocks * 512
    return total


def cleanup_abandoned(cache: Path, allow_roots: list[Path], dry_run: bool) -> dict:
    if not allow_roots:
        raise CacheError("cleanup needs at least one explicit --allow-root")
    roots = tuple(sorted({str(r.resolve(strict=False)) for r in allow_roots}))
    if "/" in roots:
        raise CacheError("refusing / as an allowed cleanup root")
    cache = cache.resolve(strict=False)
    with exclusive_lock(cache / ".prune.lock"):
        report = {
            "ok": True, "dry_run": bool(dry_run), "cache": str(cache),
            "scanned": 0, "removed": 0, "kept": 0, "busy": 0,
            "freed_bytes": 0, "removed_stores": [],
        }
        ws = cache / "v1" / "ws"
        if not ws.exists():
            return report
        wst = os.lstat(ws)
        if not stat.S_ISDIR(wst.st_mode) or wst.st_uid != os.getuid():
            raise CacheError(f"workspace cache is not an owned directory: {ws}")
        for entry in sorted(os.scandir(ws), key=lambda e: e.name):
            if not STORE_NAME.fullmatch(entry.name):
                continue
            try:
                st = entry.stat(follow_symlinks=False)
            except OSError:
                continue
            if not stat.S_ISDIR(st.st_mode) or st.st_uid != os.getuid():
                continue
            report["scanned"] += 1
            store = Path(entry.path)
            origin = store / "origin"
            try:
                ost = os.lstat(origin)
                if not stat.S_ISREG(ost.st_mode) or ost.st_uid != os.getuid() or ost.st_size > ORIGIN_LIMIT:
                    raise CacheError("unexpected origin file")
                data = json.loads(_read_small_regular(origin, ORIGIN_LIMIT))
                if not isinstance(data, dict) or data.get("version") != 1:
                    raise CacheError("unsupported origin")
                if data.get("kind") != 0 or data.get("slot") is not None:
                    raise CacheError("not a workspace store")
                physical = data.get("physical_path")
                if not isinstance(physical, str) or not physical or "\0" in physical or not os.path.isabs(physical):
                    raise CacheError("bad physical path")
            except (OSError, ValueError, CacheError, UnicodeError):
                report["kept"] += 1
                continue
            candidates = {os.path.normpath(physical), os.path.realpath(physical)}
            if any(os.path.lexists(p) for p in candidates):
                report["kept"] += 1
                continue
            if not any(_under(p, roots) for p in candidates):
                report["kept"] += 1
                continue
            lock = try_store_lock(cache, entry.name)
            if lock is None:
                report["busy"] += 1
                continue
            try:
                if any(os.path.lexists(p) for p in candidates):
                    report["kept"] += 1
                    continue
                size = _tree_bytes(store)
                if not dry_run:
                    shutil.rmtree(store)
                report["removed"] += 1
                report["freed_bytes"] += size
                report["removed_stores"].append(entry.name)
            except FileNotFoundError:
                report["kept"] += 1
            finally:
                _close_store_lock(lock)
        return report


def _prune_command(cache: Path, max_gb: int, dry_run: bool, json_output: bool) -> list[str]:
    cmd = ["blood", "cache", "prune", "--max-gb", str(max_gb)]
    if dry_run:
        cmd.append("--dry-run")
    if json_output:
        cmd.append("--json")
    return cmd


def _prune_env(cache: Path, max_gb: int) -> dict[str, str]:
    env = os.environ.copy()
    env["BLOOD_CACHE_DIR"] = str(cache)
    env.setdefault("BLOOD_PKG_CACHE", str(cache / "v1" / "pkgs"))
    env.setdefault("BLOOD_CACHE_MAX_GB", str(max_gb))
    return env


def run_prune(cache: Path, max_gb: int, dry_run: bool = False, json_output: bool = False,
              quiet: bool = False) -> int:
    cmd = _prune_command(cache, max_gb, dry_run, json_output)
    env = _prune_env(cache, max_gb)
    try:
        result = subprocess.run(cmd, env=env, text=True,
                                stdout=subprocess.PIPE if quiet else None,
                                stderr=subprocess.PIPE if quiet else None)
    except OSError as err:
        if not quiet:
            print(f"blood_cache: cannot run {' '.join(cmd)}: {err}", file=sys.stderr)
        return 127
    if quiet and result.returncode != 0:
        if result.stderr:
            print(result.stderr.rstrip(), file=sys.stderr)
        else:
            print(f"blood_cache: cache prune failed with exit {result.returncode}", file=sys.stderr)
    return result.returncode


def _default_cleanup_roots() -> list[Path]:
    roots = [repo_root(), Path(os.environ.get("HOME") or Path.home()) / ".threadlane-worktrees"]
    optional = os.environ.get("THREADLANE_CACHE_ROOTS")
    if optional:
        for item in optional.split(os.pathsep):
            if item:
                roots.append(Path(item))
    return roots


def maintain_owned(root: Path, cache: Path, max_gb: int, clean: bool, prune: bool) -> None:
    if not clean and not prune:
        return
    with exclusive_lock(root / ".lock"):
        if clean:
            try:
                cleanup_abandoned(cache, _default_cleanup_roots(), dry_run=False)
            except (OSError, CacheError) as err:
                print(f"blood_cache: abandoned-store cleanup skipped: {err}", file=sys.stderr)
        if prune:
            code = run_prune(cache, max_gb, quiet=True)
            if code != 0:
                print(f"blood_cache: cache prune did not finish cleanly (exit {code})", file=sys.stderr)


def _run_command(command: list[str], env: dict[str, str]) -> int:
    state: dict[str, object] = {"signal": None, "child": None}

    def forward(signum, _frame):
        state["signal"] = signum
        child = state["child"]
        if child is not None and child.poll() is None:
            try:
                child.send_signal(signum)
            except ProcessLookupError:
                pass

    previous = {}
    for signum in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        previous[signum] = signal.signal(signum, forward)
    child = None
    try:
        try:
            child = subprocess.Popen(command, env=env)
        except OSError as err:
            print(f"blood_cache: cannot run {command[0]}: {err}", file=sys.stderr)
            return 127
        state["child"] = child
        pending = state["signal"]
        if pending is not None and child.poll() is None:
            try:
                child.send_signal(int(pending))
            except ProcessLookupError:
                pass
        code = child.wait()
        if code < 0:
            return 128 - code
        return code
    finally:
        for signum, handler in previous.items():
            signal.signal(signum, handler)


def budget_gb(value: int | None) -> int:
    if value is not None:
        if value < 0:
            raise CacheError("--max-gb must be a non-negative integer")
        return value
    raw = os.environ.get("THREADLANE_BLOOD_MAX_GB")
    if raw is None or raw == "":
        return DEFAULT_MAX_GB
    try:
        parsed = int(raw)
    except ValueError as err:
        raise CacheError("THREADLANE_BLOOD_MAX_GB must be a non-negative integer") from err
    if parsed < 0:
        raise CacheError("THREADLANE_BLOOD_MAX_GB must be a non-negative integer")
    return parsed


def _owned_or_external(root_arg: str | None, honor_external: bool):
    if root_arg is not None:
        root, cache = ensure_owned_root(root_arg)
        return root, cache, True
    if os.environ.get("THREADLANE_VALIDATION_CACHE"):
        root, cache = ensure_owned_root(cache_container())
        return root, cache, True
    if honor_external and os.environ.get("BLOOD_CACHE_DIR"):
        cache = external_cache(os.environ["BLOOD_CACHE_DIR"])
        return None, cache, False
    root, cache = ensure_owned_root(cache_container())
    return root, cache, True


def _fmt_report(report: dict) -> str:
    return (f"{report['cache']}: scanned {report['scanned']} workspace stores, "
            f"removed {report['removed']}, kept {report['kept']}, "
            f"busy {report['busy']}, freed {report['freed_bytes']} bytes"
            f"{' (dry run)' if report['dry_run'] else ''}")


def cmd_path(args) -> int:
    if args.cache:
        print(external_cache(args.cache))
        return 0
    _, cache, _ = _owned_or_external(args.root, honor_external=not args.owned)
    print(cache)
    return 0


def cmd_run(args) -> int:
    command = list(args.command)
    if command and command[0] == "--":
        command = command[1:]
    if not command:
        raise CacheError("run needs a command after --")
    budget = budget_gb(args.max_gb)
    root, cache, owned = _owned_or_external(args.root, honor_external=True)
    env = os.environ.copy()
    if owned:
        env["BLOOD_CACHE_DIR"] = str(cache)
        env["BLOOD_PKG_CACHE"] = str(cache / "v1" / "pkgs")
        env["BLOOD_CACHE_MAX_GB"] = str(budget)
    else:
        env.setdefault("BLOOD_PKG_CACHE", str(cache / "v1" / "pkgs"))
        env.setdefault("BLOOD_CACHE_MAX_GB", str(budget))
    try:
        code = _run_command(command, env)
    finally:
        if owned and root is not None:
            maintain_owned(root, cache, budget,
                           clean=not args.no_clean, prune=not args.no_prune)
    return code


def cmd_prune(args) -> int:
    budget = budget_gb(args.max_gb)
    if args.cache:
        cache = external_cache(args.cache)
        return run_prune(cache, budget, args.dry_run, args.json, quiet=False)
    root, cache, owned = _owned_or_external(args.root, honor_external=not args.owned)
    if not owned or root is None:
        return run_prune(cache, budget, args.dry_run, args.json, quiet=False)
    with exclusive_lock(root / ".lock"):
        return run_prune(cache, budget, args.dry_run, args.json, quiet=False)


def cmd_clean(args) -> int:
    if not args.allow_root:
        raise CacheError("clean-abandoned needs at least one --allow-root")
    roots = [absolute(item) for item in args.allow_root]
    if args.cache:
        cache = external_cache(args.cache)
    else:
        root, cache, owned = _owned_or_external(args.root, honor_external=not args.owned)
        if owned and root is not None:
            with exclusive_lock(root / ".lock"):
                report = cleanup_abandoned(cache, roots, args.dry_run)
            return _print_clean(report, args.json)
    report = cleanup_abandoned(cache, roots, args.dry_run)
    return _print_clean(report, args.json)


def _print_clean(report: dict, json_output: bool) -> int:
    if json_output:
        print(json.dumps(report, sort_keys=True))
    else:
        print(_fmt_report(report))
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)

    p = sub.add_parser("path", help="print the controlled compiler cache directory")
    p.add_argument("--root", help="owned validation cache container")
    p.add_argument("--cache", help="explicit compiler cache directory")
    p.add_argument("--owned", action="store_true", help="ignore an ambient BLOOD_CACHE_DIR")
    p.set_defaults(func=cmd_path)

    p = sub.add_parser("run", help="run a command with the controlled cache and bounded maintenance")
    p.add_argument("--root", help="owned validation cache container")
    p.add_argument("--max-gb", type=int, help=f"cache budget in GiB (default {DEFAULT_MAX_GB})")
    p.add_argument("--no-clean", action="store_true", help="skip abandoned-store cleanup")
    p.add_argument("--no-prune", action="store_true", help="skip the final official cache prune")
    p.add_argument("command", nargs=argparse.REMAINDER)
    p.set_defaults(func=cmd_run)

    p = sub.add_parser("prune", help="run the official Blood cache prune")
    p.add_argument("--root", help="owned validation cache container")
    p.add_argument("--cache", help="explicit compiler cache directory")
    p.add_argument("--owned", action="store_true", help="ignore an ambient BLOOD_CACHE_DIR")
    p.add_argument("--max-gb", type=int, help=f"cache budget in GiB (default {DEFAULT_MAX_GB})")
    p.add_argument("--dry-run", action="store_true")
    p.add_argument("--json", action="store_true")
    p.set_defaults(func=cmd_prune)

    p = sub.add_parser("clean-abandoned", help="remove only verified dead workspace stores")
    p.add_argument("--root", help="owned validation cache container")
    p.add_argument("--cache", help="explicit compiler cache directory")
    p.add_argument("--owned", action="store_true", help="ignore an ambient BLOOD_CACHE_DIR")
    p.add_argument("--allow-root", action="append", default=[],
                   help="origin checkout root allowed for removal (repeatable, required)")
    p.add_argument("--dry-run", action="store_true")
    p.add_argument("--json", action="store_true")
    p.set_defaults(func=cmd_clean)
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    try:
        return int(args.func(args))
    except CacheError as err:
        print(f"blood_cache: {err}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
