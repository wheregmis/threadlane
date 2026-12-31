#!/usr/bin/env python3
"""Conservative Blood PR validation selection. Run the base revision's copy in CI."""
from __future__ import annotations

import argparse
from dataclasses import dataclass
import os
import re
import subprocess
import sys

# Explicit, narrow allowlists. A new path is full until deliberately reviewed.
DOCS = frozenset({
    "README.md", "blood/README.md", "blood/RELEASE.md",
    "blood/routine-handoff.md", "blood/routine-inventory.md",
    "relay/README.md", "relay-client/README.md", "website/README.md",
})
# Rendering/visual navigation leaves only; e.g. views, links, pictures, policy,
# security controls, scheduling, provider/storage/relay code stay full.
QUICK = frozenset({
    "blood/faces.blood", "blood/gallery.blood", "blood/graph.blood",
    "blood/phone_scroll.blood", "blood/symbols.blood",
})
# Runtime/transport/auth/config/dependency changes remain full. Test-only JS
# changes still exercise the actual relay and native hub/worker, not just Node.
RELAY_TESTS = frozenset({
    "relay/test/login.test.mjs", "relay/test/mac.test.mjs",
    "relay/test/relay.test.mjs", "relay-client/test/admission.test.mjs",
    "relay-client/test/channel.test.mjs", "relay-client/test/login.test.mjs",
    "relay-client/test/phone.test.mjs",
})
# Website had its own workflow before Blood acquired a PR status for every path.
SITE = frozenset({
    "website/index.html", "website/site.js", "website/style.css",
    "website/test_site.py", "website/fonts/anton-OFL.txt",
    "website/fonts/anton.woff2", "website/fonts/victor-mono-400.woff2",
    "website/fonts/victor-mono-700.woff2", "website/fonts/victor-mono-OFL.txt",
})
HEX = re.compile(r"^[0-9a-f]{40}$")


@dataclass(frozen=True)
class Plan:
    mode: str = "full"
    targets: tuple[str, ...] = ()
    reason: str = "unknown or shared changes"


def git(*args: str) -> bytes:
    return subprocess.check_output(["git", *args], stderr=subprocess.PIPE)


def changes(before: str, after: str) -> tuple[tuple[str, str, str, str], ...]:
    """Read machine-format paths (incl. spaces) and modes; never follow renames."""
    data = git("diff", "--raw", "-z", "--no-abbrev", "--no-renames",
               "--no-ext-diff", "--no-textconv", before, after, "--")
    if not data:
        return ()
    fields = data.split(b"\0")
    if fields[-1] != b"" or len(fields) % 2 != 1:
        raise ValueError("unexpected raw diff")
    result = []
    for offset in range(0, len(fields)-1, 2):
        header = fields[offset].decode("ascii").split()
        if len(header) != 5 or not header[0].startswith(":"):
            raise ValueError("unexpected raw diff header")
        old, new, status = header[0][1:], header[1], header[4]
        path = fields[offset+1].decode("utf-8", errors="strict")
        result.append((path, old, new, status))
    return tuple(sorted(result))


def choose(rows: tuple[tuple[str, str, str, str], ...]) -> Plan:
    if not rows:
        return Plan(reason="empty diff")
    # No symlink/submodule, type/permission change, delete/add/rename, or
    # unusual status can enter a quick lane. Even a new documentation file
    # needs the full first validation because its use is not yet known.
    if any(status != "M" or old != "100644" or new != "100644"
           for _, old, new, status in rows):
        return Plan(reason="file addition/deletion/type/mode change")
    paths = {path for path, _, _, _ in rows}
    if paths <= DOCS:
        return Plan("docs", reason="only reviewed documentation files changed")
    code = paths - DOCS
    if code <= SITE:
        return Plan("site", reason="static website only; run website validation")
    if code <= QUICK:
        return Plan("quick", tuple(sorted(path.removeprefix("blood/") for path in code)),
                    "reviewed rendering leaves; use all-reaching Blood tests")
    if code <= RELAY_TESTS:
        return Plan("relay", reason="relay test-only changes; verify native relay fixture")
    return Plan()


def classify(base: str, head: str, checkout: str, branch: str, force: bool) -> Plan:
    if force:
        return Plan(reason="explicit full-ci label")
    if branch.startswith(("integration/", "release/", "merge-queue/", "gh-readonly-queue/")):
        return Plan(reason="consolidated merge candidate")
    if any(not HEX.fullmatch(sha) for sha in (base, head, checkout)):
        return Plan(reason="invalid commit identity")
    try:
        for sha in (base, head, checkout):
            if git("cat-file", "-t", sha).strip() != b"commit":
                return Plan(reason="unverified commit type")
        if git("rev-parse", "HEAD").decode("ascii").strip() != checkout:
            return Plan(reason="checkout identity mismatch")
        parents = git("show", "-s", "--format=%P", checkout).decode("ascii").split()
        if parents != [base, head]:
            return Plan(reason="checkout is not the exact event's two-parent PR merge")
        merges = git("merge-base", "--all", base, head).decode("ascii").split()
        if len(merges) != 1:
            return Plan(reason="ambiguous merge base")
        common = merges[0]
        if git("rev-list", "--merges", f"{common}..{head}").strip():
            return Plan(reason="PR contains merge commits")
        authored = changes(common, head)
        # Also inspect what is actually tested. A synthetic merge whose changed
        # paths/modes differ from the PR author diff is not a quick candidate.
        if changes(base, checkout) != authored:
            return Plan(reason="author and tested merge changes differ")
        return choose(authored)
    except (OSError, ValueError, UnicodeError, subprocess.CalledProcessError):
        return Plan(reason="missing history or unrecognized diff")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--base", required=True)
    parser.add_argument("--head", required=True)
    parser.add_argument("--checkout", required=True)
    parser.add_argument("--branch", required=True)
    parser.add_argument("--force-full", action="store_true")
    args = parser.parse_args()
    plan = classify(args.base, args.head, args.checkout, args.branch, args.force_full)
    out = f"mode={plan.mode}\ntargets={' '.join(plan.targets)}\nreason={plan.reason}\n"
    # The only interpolated output is allowlisted filenames and static reasons.
    if output := os.environ.get("GITHUB_OUTPUT"):
        with open(output, "a", encoding="utf-8") as file:
            file.write(out)
    else:
        print(out, end="")
    print(f"Blood PR validation: {plan.mode} ({plan.reason})", file=sys.stderr)


if __name__ == "__main__":
    main()
