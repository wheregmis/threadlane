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
import signal
import shutil
import stat
import subprocess
import sys
import tempfile
import time

MARKER = ".threadlane-owned"
MARKER_TEXT = "threadlane validation cache v1\n"
CACHE_NAME = "blood"
DEFAULT_MAX_GB = 4
STORE_NAME = re.compile(r"^[0-9a-f]{32}$")
ORIGIN_LIMIT = 65536
QUARANTINE_NAME = ".threadlane-quarantine"
CACHE_PHASES = frozenset({"build", "check", "test", "run", "dev", "release"})
K2_FILES = frozenset({"HEAD", "backing.seal", "journal", "objects", "owner", "owner.info"})
HEX64_RE = re.compile(r"^[0-9a-f]{64}$")
CHECKOUT_RE = re.compile(r"^checkout-(?:root|store)\.[A-Za-z0-9._-]+$")
RUN_RE = re.compile(r"^run-[0-9]+\.json$")
CLOSE_CACHE_RE = re.compile(r"^[bckmntu]-[0-9a-f]{64}(?:-[0-9]+)?(?:-[0-9a-f]{64})?\.bin$")
K2_OBJECT_RE = re.compile(
    r"^(?:[a-z][a-z0-9-]*(?:-[0-9a-f]{16,})+(?:-[0-9]+)?|scan-table)\.v[0-9]+(?:\.[a-z0-9]+)?$")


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


def _lstat(path: os.PathLike[str] | str) -> os.stat_result:
    return os.lstat(path)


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


def _owned_dir(path: Path, label: str, *, missing_ok: bool = False,
               mode_check: bool = True, private_bits: int = 0o022) -> os.stat_result | None:
    try:
        st = _lstat(path)
    except FileNotFoundError:
        if missing_ok:
            return None
        raise CacheError(f"{label} is missing: {path}") from None
    except OSError as err:
        raise CacheError(f"{label} is unavailable: {path}: {err}") from err
    if not stat.S_ISDIR(st.st_mode) or stat.S_ISLNK(st.st_mode):
        raise CacheError(f"{label} is not a real directory: {path}")
    if st.st_uid != os.getuid():
        raise CacheError(f"{label} is not owned by this user: {path}")
    if mode_check and st.st_mode & private_bits:
        raise CacheError(f"{label} must not be writable by group or others: {path}")
    return st


def _make_dir(path: Path, label: str, private: bool = True) -> None:
    try:
        path.mkdir(mode=0o700)
        os.chmod(path, 0o700)
    except FileExistsError:
        pass
    except OSError as err:
        raise CacheError(f"cannot create {label}: {path}: {err}") from err
    _owned_dir(path, label, mode_check=True,
               private_bits=0o077 if private else 0o022)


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
    # Concurrent first runs may both see a missing container. Lock its actual
    # directory before claiming the marker, without injecting a lock into an
    # unmarked user's existing directory or chmod'ing an existing path.
    resolved.mkdir(mode=0o700, parents=True, exist_ok=True)
    root_fd = os.open(resolved, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC)
    try:
        fcntl.flock(root_fd, fcntl.LOCK_EX)
        st = os.fstat(root_fd)
        if _identity(st) != _identity(os.lstat(resolved)):
            raise CacheError(f"cache root changed during initialization: {resolved}")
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
    finally:
        os.close(root_fd)


def external_cache(path: os.PathLike[str] | str) -> Path:
    cache = absolute(path)
    _owned_dir(cache, "cache", mode_check=True)
    resolved = Path(os.path.realpath(cache))
    _owned_dir(resolved, "cache", mode_check=True)
    return resolved


@contextmanager
def exclusive_lock(path: Path, mode: int = 0o600):
    try:
        fd = os.open(path, os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW | os.O_CLOEXEC, mode)
    except OSError as err:
        raise CacheError(f"cannot lock {path}: {err}") from err
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
        yield
    finally:
        try:
            fcntl.flock(fd, fcntl.LOCK_UN)
        finally:
            os.close(fd)


def try_store_lock(cache: Path, name: str):
    _owned_dir(cache, "compiler cache", mode_check=True)
    v1 = cache / "v1"
    _owned_dir(v1, "cache v1", mode_check=False)
    locks = v1 / "locks"
    _make_dir(locks, "cache lock directory", private=False)
    try:
        fd = os.open(locks / f"{name}.lock",
                     os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW | os.O_CLOEXEC, 0o644)
    except OSError as err:
        raise CacheError(f"cannot lock workspace {name}: {err}") from err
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


def _under(path: str, root: str) -> bool:
    try:
        return path != root and os.path.commonpath([path, root]) == root
    except ValueError:
        return False


RootIdentity = tuple[str, int, int]


def _identity(st):
    return st.st_dev, st.st_ino


def _root_matches(root: RootIdentity) -> bool:
    try:
        st = _lstat(root[0])
        return stat.S_ISDIR(st.st_mode) and not stat.S_ISLNK(st.st_mode) and st.st_uid == os.getuid() and _identity(st) == root[1:]
    except OSError:
        return False


def _validate_allowed_roots(allow_roots: list[Path]) -> tuple[RootIdentity, ...]:
    roots: list[RootIdentity] = []
    for item in allow_roots:
        root = absolute(item)
        try:
            st = _lstat(root)
        except OSError as err:
            raise CacheError(f"allowed cleanup root is unavailable: {root}: {err}") from err
        if not stat.S_ISDIR(st.st_mode) or stat.S_ISLNK(st.st_mode) or st.st_uid != os.getuid():
            raise CacheError(f"allowed cleanup root is not an owned real directory: {root}")
        try:
            canonical = os.path.realpath(root)
        except (OSError, ValueError, RuntimeError) as err:
            raise CacheError(f"allowed cleanup root cannot be resolved: {root}: {err}") from err
        if canonical == "/":
            raise CacheError("refusing / as an allowed cleanup root")
        try:
            cst = _lstat(canonical)
        except OSError as err:
            raise CacheError(f"allowed cleanup root is unavailable: {canonical}: {err}") from err
        if not stat.S_ISDIR(cst.st_mode) or stat.S_ISLNK(cst.st_mode) or cst.st_uid != os.getuid():
            raise CacheError(f"allowed cleanup root is not an owned real directory: {canonical}")
        if _identity(st) != _identity(cst):
            raise CacheError(f"allowed cleanup root changed: {root}")
        roots.append((canonical, cst.st_dev, cst.st_ino))
    if not roots:
        raise CacheError("cleanup needs at least one explicit --allow-root")
    return tuple(sorted(set(roots), key=lambda r: len(r[0]), reverse=True))


def _canonical_under(path: str, roots: tuple[RootIdentity, ...]) -> tuple[str, RootIdentity] | None:
    try:
        canonical = os.path.realpath(path)
    except (OSError, ValueError, RuntimeError):
        return None
    for root in roots:
        if _under(canonical, root[0]):
            return canonical, root
    return None


def _probe_origin(canonical: str, root: RootIdentity) -> bool | None:
    """True=absent, False=present, None=unknown; verify every observed ancestor."""
    if not _root_matches(root):
        return None
    try:
        rel = os.path.relpath(canonical, root[0])
    except ValueError:
        return None
    if rel in ("", ".", "..") or rel.startswith(".." + os.sep):
        return None
    current = root[0]
    ancestors = [root]
    def stable():
        return all(_root_matches(a) for a in ancestors)
    for part in rel.split(os.sep):
        if not part or part == ".":
            continue
        if part == "..":
            return None
        current = os.path.join(current, part)
        try:
            st = _lstat(current)
        except FileNotFoundError:
            return True if stable() else None
        except OSError:
            return None
        # Do not infer abandonment across a nested mount, symlink or foreign owner.
        if stat.S_ISLNK(st.st_mode) or not stat.S_ISDIR(st.st_mode) or st.st_dev != root[1] or st.st_uid != os.getuid():
            return None
        ancestors.append((current, st.st_dev, st.st_ino))
    return False if stable() else None


def _store_origin(store: Path) -> str | None:
    origin = store / "origin"
    try:
        ost = _lstat(origin)
        if not stat.S_ISREG(ost.st_mode) or stat.S_ISLNK(ost.st_mode) or ost.st_uid != os.getuid():
            return None
        if ost.st_size > ORIGIN_LIMIT:
            return None
        data = json.loads(_read_small_regular(origin, ORIGIN_LIMIT))
        if not isinstance(data, dict) or data.get("version") != 1:
            return None
        if data.get("kind") != 0 or data.get("slot") is not None:
            return None
        physical = data.get("physical_path")
        if not isinstance(physical, str) or not physical or "\0" in physical or not os.path.isabs(physical):
            return None
    except (OSError, ValueError, CacheError, UnicodeError):
        return None
    return physical


def _store_eligible(store: Path, roots: tuple[RootIdentity, ...]) -> bool:
    physical = _store_origin(store)
    located = _canonical_under(physical, roots) if physical else None
    return located is not None and _probe_origin(*located) is True


def _origin_witness(store: Path, roots: tuple[RootIdentity, ...], st, present_only: bool) -> list | None:
    physical = _store_origin(store)
    located = _canonical_under(physical, roots) if physical else None
    if located is None:
        return None
    canonical, root = located
    observed = _probe_origin(canonical, root)
    if observed is None or (present_only and observed is not False):
        return None
    return [canonical, list(root), st.st_dev, st.st_ino]


def _read_witnesses(path: Path) -> dict:
    try:
        st = _lstat(path)
    except FileNotFoundError:
        return {}
    if not stat.S_ISREG(st.st_mode) or st.st_uid != os.getuid() or st.st_size > 8 * 1024 * 1024:
        raise CacheError("validation origin witness file is unavailable or invalid")
    try:
        data = json.loads(_read_small_regular(path, 8 * 1024 * 1024))
    except (ValueError, UnicodeError) as err:
        raise CacheError("invalid validation origin witness data") from err
    if not isinstance(data, dict):
        raise CacheError("invalid validation origin witness data")
    return data


def _write_witnesses(path: Path, values: dict) -> None:
    # Cache root is private; publish the metadata atomically under prune lock.
    tmp = None
    try:
        with tempfile.NamedTemporaryFile(mode="w", dir=path.parent, prefix=".origins-", delete=False) as f:
            tmp = Path(f.name)
            json.dump(values, f, sort_keys=True)
        os.replace(tmp, path)
    finally:
        if tmp is not None and tmp.exists():
            tmp.unlink()


class UnexpectedStoreContent(RuntimeError):
    pass


def _allowed_child(parent: tuple[str, ...], name: str, is_dir: bool) -> bool:
    """Exact allowlist of observed Blood 0.0.27/0.0.28 generated stores."""
    if parent == ():
        return (is_dir and name == "f47") or (not is_dir and name == "origin")
    if parent == ("f47",):
        if is_dir:
            return name in {"k2", "k2-cache", "k2-objects", "k2-tests", "test-runs", "k2-runs", "k2-verdicts"}
        return name in {".prune.lock", "k2-staged-checkout", "k2-staged-checkout.lock",
                        "k2-test.lock", "k2.init.lock"}
    if parent == ("f47", "k2") or (
            len(parent) == 4 and parent[0] == "f47" and parent[1] == "k2-cache"
            and parent[2] in CACHE_PHASES and parent[3] == "cursor"):
        return not is_dir and name in K2_FILES
    if parent == ("f47", "k2-cache"):
        if is_dir:
            return name in {"presentations-v2", "selected-build", "spare"} or name in CACHE_PHASES
        return (name in {"sources.stat", "staged-catalog", "staged-checkout.index",
                         "staged-checkout.pack", "staged-sites", "HEAD", "accepted-catalog",
                         "cache.lock", "checkout.index", "checkout.pack", "intern.a", "memo.a", "sites"}
                or bool(CHECKOUT_RE.match(name))
                or (name.endswith(".lock") and name[:-5] in CACHE_PHASES))
    if parent == ("f47", "k2-cache", "spare"):
        return not is_dir and name in {"intern.pack", "memo.pack"}
    if parent == ("f47", "k2-cache", "selected-build"):
        return name == "close-cache" if is_dir else name in {"HEAD", "cache.lock", "intern.a", "memo.a"}
    if (len(parent) == 3 and parent[0] == "f47" and parent[1] == "k2-cache"
            and parent[2] in CACHE_PHASES):
        if is_dir:
            return name in {"close-cache", "cursor", "presentations-v2"}
        return (name in {"cache.lock", "checkout.index", "checkout.pack", "cursor.init.lock",
                         "intern.a", "memo.a", "selection.index", "sites", "sources.stat"}
                or (name.endswith(".lock") and name[:-5] in CACHE_PHASES))
    if (len(parent) == 4 and parent[0] == "f47" and parent[1] == "k2-cache"
            and parent[2] in CACHE_PHASES and parent[3] == "presentations-v2") or parent == ("f47", "k2-cache", "presentations-v2"):
        return not is_dir and bool(HEX64_RE.match(name))
    if parent == ("f47", "k2-tests"):
        return is_dir and name in {"bundle", "cohort"}
    if parent == ("f47", "k2-tests", "bundle"):
        return is_dir and name == "cohort"
    if parent in {("f47", "k2-tests", "bundle", "cohort"), ("f47", "k2-tests", "cohort")}:
        if is_dir:
            return name == "close-cache"
        return name in {"HEAD", "cache.lock", "intern.a", "memo.a"}
    if parent and parent[-1] == "close-cache":
        return not is_dir and (name == "close-cache.lock" or bool(CLOSE_CACHE_RE.match(name)))
    if parent == ("f47", "test-runs"):
        return not is_dir and (name in {"run.lock", "timings.lock", "timings.json"}
                               or bool(RUN_RE.match(name)))
    if parent == ("f47", "k2-objects"):
        if is_dir:
            return name in {"object_receipt", "finished", "dev-arm64", "dev-provider"}
        return bool(K2_OBJECT_RE.match(name))
    if parent == ("f47", "k2-objects", "object_receipt"):
        return not is_dir and bool(re.fullmatch(r"[0-9a-f]{64}\.(?:k2r|glueset)", name))
    if parent == ("f47", "k2-objects", "finished"):
        return not is_dir and bool(HEX64_RE.match(name))
    # Native macOS dev compiler artifacts: only the observed exact subtrees
    # and content-hash filenames, never an arbitrary directory or extension.
    if parent == ("f47", "k2-objects", "dev-arm64"):
        return is_dir and name == "streams"
    if parent == ("f47", "k2-objects", "dev-arm64", "streams"):
        return not is_dir and bool(re.fullmatch(r"[0-9a-f]{64}\.(?:bin|k2\.(?:hot|index|receipt)|lock)", name))
    if parent == ("f47", "k2-objects", "dev-provider"):
        return (name == "objects" or bool(HEX64_RE.fullmatch(name))) if is_dir else bool(
            re.fullmatch(r"[0-9a-f]{64}\.(?:jobs\.)?lock", name))
    if parent == ("f47", "k2-objects", "dev-provider", "objects"):
        return not is_dir and bool(re.fullmatch(r"[0-9a-f]{64}\.o(?:\.digest)?", name))
    if parent[:3] == ("f47", "k2-objects", "dev-provider") and len(parent) == 4 and HEX64_RE.fullmatch(parent[3]):
        return not is_dir and name in {"libblood_rt_dev.dylib", "receipt"}
    if parent == ("f47", "k2-runs"):
        return not is_dir and (name in {"revocation", "revocation.lock"} or bool(HEX64_RE.fullmatch(name)))
    if parent == ("f47", "k2-verdicts"):
        return is_dir and bool(re.fullmatch(r"[0-9a-f]{2}", name))
    if parent[:2] == ("f47", "k2-verdicts") and len(parent) == 3:
        return not is_dir and bool(HEX64_RE.fullmatch(name)) and name.startswith(parent[2])
    return False


def _store_layout_known(store: Path) -> bool:
    try:
        st = _lstat(store)
        if not stat.S_ISDIR(st.st_mode) or stat.S_ISLNK(st.st_mode) or st.st_uid != os.getuid():
            return False

        def walk(path: Path, parent: tuple[str, ...]) -> bool:
            with os.scandir(path) as scanned:
                entries = sorted(scanned, key=lambda e: e.name)
            for entry in entries:
                est = _lstat(entry.path)
                if est.st_uid != os.getuid() or stat.S_ISLNK(est.st_mode):
                    return False
                is_dir = stat.S_ISDIR(est.st_mode)
                if not is_dir and not stat.S_ISREG(est.st_mode):
                    return False
                if not _allowed_child(parent, entry.name, is_dir):
                    return False
                if is_dir and not walk(Path(entry.path), parent + (entry.name,)):
                    return False
            return True

        return walk(store, ())
    except OSError:
        return False


def _remove_known_tree(path: Path, parent: tuple[str, ...] = ()) -> None:
    with os.scandir(path) as scanned:
        entries = sorted(scanned, key=lambda e: e.name)
    for entry in entries:
        try:
            est = _lstat(entry.path)
        except OSError as err:
            raise UnexpectedStoreContent(f"store entry changed: {entry.path}: {err}") from err
        if est.st_uid != os.getuid() or stat.S_ISLNK(est.st_mode):
            raise UnexpectedStoreContent(f"unexpected store entry: {entry.path}")
        is_dir = stat.S_ISDIR(est.st_mode)
        if not is_dir and not stat.S_ISREG(est.st_mode):
            raise UnexpectedStoreContent(f"unexpected store entry: {entry.path}")
        if not _allowed_child(parent, entry.name, is_dir):
            raise UnexpectedStoreContent(f"unexpected store entry: {entry.path}")
        if is_dir:
            _remove_known_tree(Path(entry.path), parent + (entry.name,))
            os.rmdir(entry.path)
        else:
            os.unlink(entry.path)


def _restore_quarantine(quarantine: Path, store: Path) -> bool:
    try:
        _lstat(store)
        return False
    except FileNotFoundError:
        pass
    except OSError:
        return False
    try:
        os.rename(quarantine, store)
        return True
    except OSError:
        return False


def _tree_bytes(path: Path) -> int:
    def fail(err: OSError) -> None:
        raise err

    total = 0
    for base, dirs, files in os.walk(path, followlinks=False, onerror=fail):
        for name in dirs + files:
            st = _lstat(os.path.join(base, name))
            if not stat.S_ISDIR(st.st_mode):
                total += st.st_blocks * 512
    return total


def cleanup_abandoned(cache: Path, allow_roots: list[Path], dry_run: bool, *, verified_only: bool = False) -> dict:
    """Remove only verified dead stores matching Blood's exact generated layout.

    Coordinates with Blood's prune/workspace locks. Unexpected content or a
    concurrently replaced store is preserved (restored or left quarantined),
    never recursively deleted. This is not a guarantee against arbitrary
    uncoordinated filesystem writers.
    """
    roots = _validate_allowed_roots(allow_roots)
    cache = absolute(cache)
    _owned_dir(cache, "compiler cache", mode_check=True)
    cache = Path(os.path.realpath(cache))
    _owned_dir(cache, "compiler cache", mode_check=True)
    with exclusive_lock(cache / ".prune.lock"):
        report = {
            "ok": True, "dry_run": bool(dry_run), "cache": str(cache),
            "scanned": 0, "removed": 0, "kept": 0, "busy": 0,
            "freed_bytes": 0, "removed_stores": [], "quarantined_stores": [],
        }
        v1 = cache / "v1"
        if _owned_dir(v1, "cache v1", missing_ok=True, mode_check=False) is None:
            return report
        ws = v1 / "ws"
        if _owned_dir(ws, "workspace cache", missing_ok=True, mode_check=False) is None:
            return report
        try:
            entries = sorted(os.scandir(ws), key=lambda e: e.name)
        except OSError as err:
            raise CacheError(f"workspace cache is unreadable: {ws}: {err}") from err
        witness_path = cache / ".threadlane-origin-witnesses.json"
        witnesses = _read_witnesses(witness_path) if verified_only else {}
        next_witnesses = {}
        for entry in entries:
            if not STORE_NAME.fullmatch(entry.name):
                continue
            try:
                st = entry.stat(follow_symlinks=False)
            except OSError:
                continue
            if not stat.S_ISDIR(st.st_mode) or stat.S_ISLNK(st.st_mode) or st.st_uid != os.getuid():
                continue
            report["scanned"] += 1
            store = Path(entry.path)
            if verified_only:
                existing = witnesses.get(entry.name)
                present = _origin_witness(store, roots, st, present_only=True)
                if present is not None:
                    next_witnesses[entry.name] = present
                elif existing is not None:
                    next_witnesses[entry.name] = existing
                # Automatic sweeps need evidence this *store* previously had a live
                # source under the same root identity. Legacy/unseen origins are kept.
                if existing is None or _origin_witness(store, roots, st, present_only=False) != existing:
                    report["kept"] += 1
                    continue
            if not _store_eligible(store, roots) or not _store_layout_known(store):
                report["kept"] += 1
                continue
            lock = try_store_lock(cache, entry.name)
            if lock is None:
                report["busy"] += 1
                continue
            try:
                # Verified on Blood 0.0.27/Linux and 0.0.28/macOS: compiler commands hold an
                # exclusive flock on v1/locks/<workspace>.lock for the whole
                # operation, and cache prune holds .prune.lock exclusively.
                # Revalidate the store, dead origin and exact generated layout
                # under those locks before touching the directory.
                try:
                    current = _lstat(store)
                except OSError:
                    report["kept"] += 1
                    continue
                if (not stat.S_ISDIR(current.st_mode) or stat.S_ISLNK(current.st_mode)
                        or current.st_uid != os.getuid()
                        or _identity(current) != _identity(st)):
                    report["kept"] += 1
                    continue
                if not _store_eligible(store, roots) or not _store_layout_known(store):
                    report["kept"] += 1
                    continue
                if verified_only and _origin_witness(store, roots, current, present_only=False) != witnesses.get(entry.name):
                    report["kept"] += 1
                    continue
                if dry_run:
                    try:
                        size = _tree_bytes(store)
                    except OSError:
                        report["kept"] += 1
                        continue
                    report["removed"] += 1
                    report["freed_bytes"] += size
                    report["removed_stores"].append(entry.name)
                    continue
                quarantine_root = cache / QUARANTINE_NAME
                try:
                    _make_dir(quarantine_root, "quarantine directory", private=True)
                    quarantine = quarantine_root / f"{entry.name}-{os.getpid()}-{time.time_ns()}"
                    os.rename(store, quarantine)
                except OSError:
                    report["kept"] += 1
                    continue
                removed = False
                try:
                    moved = _lstat(quarantine)
                    if _identity(moved) != _identity(current):
                        raise UnexpectedStoreContent("store was replaced during removal")
                    if not _store_layout_known(quarantine):
                        raise UnexpectedStoreContent("unexpected files appeared in store")
                    size = _tree_bytes(quarantine)
                    _remove_known_tree(quarantine)
                    os.rmdir(quarantine)
                    removed = True
                except (OSError, UnexpectedStoreContent):
                    if not _restore_quarantine(quarantine, store):
                        report["quarantined_stores"].append(str(quarantine))
                    report["kept"] += 1
                    continue
                if removed:
                    report["removed"] += 1
                    report["freed_bytes"] += size
                    report["removed_stores"].append(entry.name)
                    next_witnesses.pop(entry.name, None)
            finally:
                _close_store_lock(lock)
        if verified_only and not dry_run:
            _write_witnesses(witness_path, next_witnesses)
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
                cleanup_abandoned(cache, _default_cleanup_roots(), dry_run=False, verified_only=True)
            except (OSError, CacheError) as err:
                print(f"blood_cache: abandoned-store cleanup skipped: {err}", file=sys.stderr)
        if prune:
            code = run_prune(cache, max_gb, quiet=True)
            if code != 0:
                print(f"blood_cache: cache prune did not finish cleanly (exit {code})", file=sys.stderr)


def _run_command(command: list[str], env: dict[str, str], *, pass_fds=()) -> int:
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
            child = subprocess.Popen(command, env=env, pass_fds=pass_fds)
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


SCRATCH_MARKER = ".threadlane-scratch"
SCRATCH_TEXT = "threadlane disposable compiler database v1\n"
SCRATCH_MAX_AGE = 3600


def _remove_scratch(path: Path, expected) -> bool:
    """Remove only our private disposable store; never sibling evidence."""
    st = _owned_dir(path, "scratch run", private_bits=0o077)
    if _identity(st) != expected or _read_small_regular(path / SCRATCH_MARKER) != SCRATCH_TEXT:
        return False
    if {entry.name for entry in path.iterdir()} - {SCRATCH_MARKER, ".lease", "db"}:
        return False
    db = path / "db"
    if _owned_dir(db, "scratch compiler database", missing_ok=True, mode_check=False):
        if not shutil.rmtree.avoids_symlink_attacks:
            raise CacheError("platform cannot safely remove a scratch tree")
        shutil.rmtree(db)
    (path / SCRATCH_MARKER).unlink()
    (path / ".lease").unlink()
    path.rmdir()
    return True


def _reap_scratch(root: Path) -> None:
    scratch = root / "scratch"
    _make_dir(scratch, "scratch compiler container")
    for path in scratch.iterdir():
        if not re.fullmatch(r"run-[A-Za-z0-9_-]+", path.name):
            continue
        fd = None
        try:
            st = _owned_dir(path, "scratch run", private_bits=0o077)
            if time.time() - st.st_mtime < SCRATCH_MAX_AGE:
                continue
            fd = os.open(path / ".lease", os.O_RDWR | os.O_NOFOLLOW | os.O_CLOEXEC)
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
            if _identity(os.fstat(fd)) != _identity(_lstat(path / ".lease")):
                continue
            _remove_scratch(path, _identity(st))
        except (OSError, CacheError, UnicodeError):
            # A live, unknown, or replaced directory is not ours to remove.
            continue
        finally:
            if fd is not None:
                os.close(fd)


def _discard_scratch_setup(path: Path, expected) -> None:
    """On setup failure, remove only the verified empty run and setup files."""
    if _identity(_owned_dir(path, "scratch run", private_bits=0o077)) != expected:
        return
    entries = list(path.iterdir())
    for entry in entries:
        st = _lstat(entry)
        if entry.name not in {SCRATCH_MARKER, ".lease"} or not stat.S_ISREG(st.st_mode) or st.st_uid != os.getuid():
            return
    for entry in entries:
        entry.unlink()
    path.rmdir()


@contextmanager
def scratch_database(root: Path):
    scratch = root / "scratch"
    _make_dir(scratch, "scratch compiler container")
    with exclusive_lock(root / ".lock"):
        _reap_scratch(root)
        path = Path(tempfile.mkdtemp(prefix="run-", dir=scratch))
        expected = _identity(_lstat(path))
        fd = None
        try:
            (path / SCRATCH_MARKER).write_text(SCRATCH_TEXT, encoding="utf-8")
            fd = os.open(path / ".lease", os.O_RDWR | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW | os.O_CLOEXEC, 0o600)
            fcntl.flock(fd, fcntl.LOCK_EX)
        except BaseException:
            if fd is not None:
                os.close(fd)
            try:
                _discard_scratch_setup(path, expected)
            except (OSError, CacheError) as err:
                print(f"blood_cache: partial scratch cleanup skipped: {err}", file=sys.stderr)
            raise
    try:
        # The actual compiler inherits this lease. Killing the wrapper must
        # not make a still-running orphan compiler look abandoned.
        yield path / "db", fd
    finally:
        cleanup_fd = None
        try:
            with exclusive_lock(root / ".lock"):
                lease_identity = _identity(os.fstat(fd))
                os.close(fd)
                fd = None
                cleanup_fd = os.open(path / ".lease", os.O_RDWR | os.O_NOFOLLOW | os.O_CLOEXEC)
                if (_identity(os.fstat(cleanup_fd)) == lease_identity
                        and _identity(_lstat(path / ".lease")) == lease_identity):
                    # A child or grandchild retaining the inherited lease
                    # keeps the run in use even after the direct child exits.
                    fcntl.flock(cleanup_fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    _remove_scratch(path, expected)
        except BlockingIOError:
            pass
        except (OSError, CacheError) as err:
            print(f"blood_cache: scratch cleanup skipped: {err}", file=sys.stderr)
        finally:
            if fd is not None:
                os.close(fd)
            if cleanup_fd is not None:
                os.close(cleanup_fd)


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
        if args.scratch_db:
            if Path(command[0]).name != "blood" or any(
                    arg == "--db" or arg.startswith("--db=") for arg in command[1:]):
                raise CacheError("--scratch-db requires a direct blood command without an explicit --db")
            # Do not touch a caller-selected external cache; scratch storage is owned.
            scratch_root = root if root is not None else ensure_owned_root(cache_container())[0]
            with scratch_database(scratch_root) as (db, lease):
                code = _run_command([command[0], "--db", str(db), *command[1:]], env, pass_fds=(lease,))
        else:
            if owned and root is not None:
                with exclusive_lock(root / ".lock"):
                    _reap_scratch(root)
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
    p.add_argument("--scratch-db", action="store_true", help="allocate and remove an isolated compiler database for a direct blood command")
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
