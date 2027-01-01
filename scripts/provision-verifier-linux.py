#!/usr/bin/env python3
"""Explicit trusted Linux station provisioning; never starts a check or agent."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import stat
import subprocess
import tempfile

BLOOD_SHA = "988ce52183d0709b86602a9cc49d8a83282b25a636c196c384806868568cba10"
RELAY = 53
READER = "threadlane-host-git-linux-v1"
SOURCE = Path(__file__).resolve().parent.parent
ENV = {"PATH": "/usr/bin:/bin", "LANG": "C", "HOME": str(Path.home())}


def run(*args, input=None):
    return subprocess.run(args, env=ENV, cwd=SOURCE, input=input, text=True,
                          capture_output=True, timeout=120, check=True).stdout.strip()


def digest(path):
    # No symlink aliases or writable-by-other files in protected tool pins.
    path = Path(path)
    if not path.is_absolute() or path.resolve(strict=True) != path:
        raise ValueError(f"Noncanonical file: {path}")
    mode = path.stat().st_mode
    if not stat.S_ISREG(mode) or mode & 0o022:
        raise ValueError(f"Unprotected file: {path}")
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def expected(path, sha):
    if not re.fullmatch(r"[0-9a-f]{64}", sha) or digest(path) != sha:
        raise ValueError("Trusted artifact checksum mismatch")


def private_dir(path):
    path.mkdir(mode=0o700, exist_ok=True)
    if path.resolve(strict=True) != path or not path.is_dir() or path.stat().st_mode & 0o077:
        raise ValueError(f"Not a private canonical directory: {path}")


def sync_dir(path):
    fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def check_release_identity(source, build, stamp):
    # Source is the clean, exact release checkout. Fail closed if the explicit
    # provisioner pin ever drifts from the native protocol, even when a worker
    # happens to advertise the stale value.
    declarations = re.findall(
        r"^const RELAY_VERSION: u64 = ([0-9]+)$",
        (source / "blood" / "relay.blood").read_text(), re.MULTILINE,
    )
    if declarations != [str(RELAY)]:
        raise ValueError("Verifier provisioner relay pin differs from exact source")
    if not isinstance(stamp, dict) or stamp.get("build") != build or type(stamp.get("relay")) is not int or stamp["relay"] != RELAY:
        raise ValueError("Released worker and source/relay do not match")


def station_profile(node, build, toolchain, archive_sha256, clang_hash, reader, candidate=None):
    profile = {
        "version": "threadlane-verifier-station-v1", "node": node, "build": build,
        "reader": reader, "toolchain": str(toolchain), "provision": archive_sha256,
        "clang_hash": clang_hash,
    }
    if candidate is not None:
        profile["candidate"] = candidate
    return profile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--node", required=True, help="Existing enrolled SSH station name")
    parser.add_argument("--worker", type=Path, required=True, help="Exact released Linux binary")
    parser.add_argument("--worker-sha256", required=True, help="Expected SHA from the trusted release")
    parser.add_argument("--toolchain", type=Path, required=True, help="Official Blood 0.0.28 installation")
    parser.add_argument("--toolchain-archive", type=Path, required=True, help="Official Blood release archive")
    parser.add_argument("--toolchain-archive-sha256", required=True, help="Independently trusted official archive SHA")
    parser.add_argument("--include-publication-candidate", action="store_true",
                        help="Explicit opt-in: also compile and pin the unactivated publication candidate helper")
    args = parser.parse_args()

    home = Path.home()
    if platform.system() != "Linux" or platform.machine() != "x86_64" or not str(home).startswith("/home/") or home.resolve() != home:
        raise ValueError("A canonical /home Linux x86-64 station is required")
    if not re.fullmatch(r"[A-Za-z0-9_-]{1,64}", args.node) or args.node.startswith("-"):
        raise ValueError("Invalid enrolled station name")
    build = run("/usr/bin/git", "rev-parse", "HEAD")
    if not re.fullmatch(r"[0-9a-f]{40}", build) or run("/usr/bin/git", "status", "--porcelain", "--untracked-files=normal"):
        raise ValueError("Use the clean exact source checkout from the release")
    expected(args.worker, args.worker_sha256)
    stamp = json.loads(run(str(args.worker), "--worker-build"))
    check_release_identity(SOURCE, build, stamp)
    expected(args.toolchain_archive, args.toolchain_archive_sha256)
    toolchain = args.toolchain
    if not toolchain.is_absolute() or toolchain.resolve(strict=True) != toolchain or toolchain.stat().st_mode & 0o022:
        raise ValueError("Use a protected canonical toolchain installation")
    expected(toolchain / "blood", BLOOD_SHA)
    # The account/operator trusts the entire installed toolchain. The archive
    # is checked against the independently obtained release checksum, and the
    # exact running compiler binary against the application-pinned digest.
    # Merely supplying an archive checksum is not an attestation of all
    # installed runtime/standard-library files or protection from this UID.
    clang = Path("/usr/bin/clang-19").resolve(strict=True)
    reader_root = home / ".threadlane-verifier-tools"
    private_dir(reader_root)
    folder = reader_root / build
    # Compile only from the matching trusted source, not from a project or
    # workflow input. Install atomically; never replace an existing helper
    # directory that a supervisor might be using.
    with tempfile.TemporaryDirectory(prefix=".build-", dir=reader_root) as temp:
        dest = Path(temp)
        reader = SOURCE / "blood" / "host-git-linux"
        names = ["threadlane-git-launcher", "threadlane-guard.so"]
        builds = [
            (names[0], [], "launcher.c"),
            (names[1], ["-shared", "-fPIC"], "guard.c"),
        ]
        if args.include_publication_candidate:
            names.append("threadlane-candidate-launcher")
            builds.append(("threadlane-candidate-launcher", [], "candidate.c"))
        for name, flags, source in builds:
            run("/usr/bin/cc", "-O2", "-Wall", "-Wextra", "-Werror", *flags,
                str(reader / source), "-o", str(dest / name))
            (dest / name).chmod(0o700)
            with (dest / name).open("rb") as file:
                os.fsync(file.fileno())
        sync_dir(dest)
        if os.path.lexists(folder):
            private_dir(folder)
            for name in names:
                if digest(folder / name) != digest(dest / name):
                    raise ValueError("Existing exact-build helper differs from the trusted source build")
        else:
            dest.rename(folder)
            sync_dir(reader_root)
    private_dir(folder)
    reader = {
        "version": READER, "launcher": str(folder / "threadlane-git-launcher"),
        "guard": str(folder / "threadlane-guard.so"),
        "launcher_hash": digest(folder / "threadlane-git-launcher"),
        "guard_hash": digest(folder / "threadlane-guard.so"),
        "git_hash": digest(Path("/usr/bin/git")),
        "loader_hash": digest(Path("/usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2")),
        "bwrap_hash": digest(Path("/usr/bin/bwrap")),
    }
    candidate = None
    if args.include_publication_candidate:
        candidate = {
            "reader": reader.copy(),
            "version": "threadlane-publication-candidate-linux-v1",
            "launcher": str(folder / "threadlane-candidate-launcher"),
            "launcher_hash": digest(folder / "threadlane-candidate-launcher"),
        }
    profile = station_profile(args.node, build, toolchain, args.toolchain_archive_sha256,
                              digest(clang), reader, candidate)
    # The native worker validates all profile identities and holds the exact
    # same supervisor/terminal lock and replay rules as start/cancel.
    print(run(str(args.worker), "--verify-provision", args.node,
              input=json.dumps(profile, separators=(",", ":")) + "\n"))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        raise SystemExit(f"Verifier not provisioned: {error}") from None
