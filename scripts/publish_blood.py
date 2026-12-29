"""Publish from the signed package directory. Only called by the main release job."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

NOTES = Path(__file__).resolve().parents[1] / "blood" / "RELEASE.md"
BETA = "threadlane-blood-update.json"
PAIR = [BETA + ".sig", BETA]  # Pointer last. Clients reject a mismatched pair.
TARGETS = {"macos_arm64": "macos-arm64.zip", "linux_x86_64": "linux-x86_64.tar.gz",
           "linux_arm64": "linux-arm64.tar.gz"}


def gh(*args):
    return subprocess.check_output(["gh", *args], text=True)


def api(path):
    return json.loads(gh("api", "repos/{owner}/{repo}/" + path))


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def digest(path):
    return "sha256:" + hashlib.sha256(Path(path).read_bytes()).hexdigest()


def assets(release):
    return {a["name"]: a["digest"] for a in release["assets"] if a["state"] == "uploaded"}


def package(version):
    files = ["threadlane-update.json", "threadlane-update.json.sig"]
    beta_archives = []
    for manifest, prefix in [("threadlane-release.json", "Threadlane"), (BETA, "Threadlane-Blood")]:
        data = json.loads(Path(manifest).read_text())
        require(data["version"] == version, "Manifest versions differ")
        files.extend([manifest, manifest + ".sig"])
        for key, suffix in TARGETS.items():
            name = f"{prefix}-{version}-{suffix}"
            require(digest(name) == "sha256:" + data[key], f"Wrong digest for {name}")
            files.append(name)
            if manifest == BETA:
                beta_archives.append(name)
    for name in files:
        require(Path(name).stat().st_size, f"Empty {name}")
    return {name: digest(name) for name in files}, beta_archives


def publish():
    sha = os.environ["GITHUB_SHA"]
    version = json.loads(Path("threadlane-release.json").read_text())["version"]
    require(re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version), "Invalid version")
    tag = "v" + version
    require(tuple(map(int, version.split("."))) > (0, 2, 2), "0.2.2 was already exposed")
    files, archives = package(version)
    require(NOTES.read_text().startswith(f"# Threadlane {version}\n"), "Update release notes")
    refs = api("git/matching-refs/tags/" + tag)
    require(isinstance(refs, list) and not refs, f"Tag conflict for {tag}")
    pages = json.loads(gh("api", "--paginate", "--slurp", "repos/{owner}/{repo}/releases"))
    require(pages and all(r["tag_name"] != tag for page in pages for r in page),
            f"Existing release or draft for {tag}")
    beta = api("releases/tags/blood")
    require(beta["prerelease"] and not any(a["name"] in archives for a in beta["assets"]),
            "Unexpected blood channel or already exposed archive")
    with tempfile.TemporaryDirectory() as backup:
        gh("release", "download", "blood", "--dir", backup, "--pattern", BETA + "*")
        for name in PAIR:
            require(digest(Path(backup, name)) == assets(beta)[name], "Invalid blood backup")
        previous = json.loads(Path(backup, BETA).read_text())["version"]
        latest = api("releases/latest")["tag_name"]
        for old in [previous, latest.removeprefix("v")]:
            require(tuple(map(int, version.split("."))) > tuple(map(int, old.split("."))),
                    f"Version already exposed or older than {old}")

        # A workflow change on main can make tagging an older SHA require extra permissions.
        require(api("git/ref/heads/main")["object"]["sha"] == sha, "Stale run. Revalidate main")
        gh("release", "create", tag, "--latest", "--target", sha, "--title",
           "Threadlane " + version, "--notes-file", str(NOTES), *files)
        stable = api("releases/latest")
        require(stable["tag_name"] == tag and assets(stable) == files and
                api("git/ref/tags/" + tag)["object"]["sha"] == sha,
                "Inspect stable release, tag and assets before repairing blood")

        # Never replace a versioned asset. A failed mirror is repaired from stable, not rebuilt.
        gh("release", "upload", "blood", *archives)
        live = assets(api("releases/tags/blood"))
        require(all(live[name] == files[name] for name in archives) and
                all(live[name] == assets(beta)[name] for name in PAIR),
                "Archive mismatch or concurrent blood change")
        try:
            for name in PAIR:
                gh("release", "upload", "blood", name, "--clobber")
            live = assets(api("releases/tags/blood"))
            require(all(live[name] == files[name] for name in PAIR), "Incomplete blood update")
        except Exception:
            for name in PAIR:
                try:
                    gh("release", "upload", "blood", str(Path(backup, name)), "--clobber")
                except subprocess.CalledProcessError:
                    print(f"::error::Could not restore {name}. Inspect blood before recovery.")
            raise


if __name__ == "__main__":
    publish()
