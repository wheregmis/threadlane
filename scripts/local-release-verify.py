#!/usr/bin/env python3
"""No-secret, read-only release provenance gate. Never executes archive code."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import plistlib
import re
import stat
import struct
import subprocess
import tarfile
import tempfile
import zipfile

REPO = "wheregmis/threadlane"
OWNER = "wheregmis"
ROOT = Path(__file__).resolve().parents[1]
PLATFORMS = ("linux-x86_64", "linux-arm64")
PREFIXES = ("Threadlane", "Threadlane-Blood")
LIMIT = 128 * 1024 * 1024
RECEIPT = "local-mac-receipt.json"
VERIFIED = "verified-local-release.json"
RETRIEVED = "retrieved-owner-mac.json"
BLOOD_SHA = "67037f4b13d6e8eacfd9f320dac2a02f9f6fe393263bed06d02ba281db2d9ee1"
GATES = ["pkg-fetch", "build-stamp", "provision", "cache", "publish", "ios-scroll",
         "macos-identity", "installer-probe", "local-release-tests", "check", "lint", "native-test",
         "bundle", "pack", "installer", "cli", "benchmark", "accounts", "worker-artifact"]


def require(ok, why):
    if not ok:
        raise ValueError(why)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def valid_sha(value, length=64):
    return isinstance(value, str) and re.fullmatch("[0-9a-f]{%d}" % length, value) is not None


def api(path):
    return json.loads(subprocess.check_output(["gh", "api", f"repos/{REPO}" + ("/"+path if path else "")]))


def pages(path, key=None):
    data = json.loads(subprocess.check_output(["gh", "api", "--paginate", "--slurp", f"repos/{REPO}/{path}"]))
    return [item for page in data for item in (page[key] if key else page)]


def download(path, size, expected):
    require(type(size) is int and 0 < size <= LIMIT, "Invalid download size")
    require(valid_sha(expected), "Invalid expected digest")
    # API paths are constructed only from validated numeric IDs, never asset URLs.
    with tempfile.TemporaryFile() as out:
        # Actions artifact ZIP uses the normal JSON accept header before its
        # redirect; release assets specifically require application/octet-stream.
        release_asset = re.fullmatch(r"releases/assets/[1-9][0-9]*",path)
        actions_artifact = re.fullmatch(r"actions/artifacts/[1-9][0-9]*/zip",path)
        require(release_asset or actions_artifact,"Invalid download API route")
        headers = ["-H","Accept: application/octet-stream"] if release_asset else []
        with subprocess.Popen(["gh","api",*headers,f"repos/{REPO}/{path}"], stdout=subprocess.PIPE) as process:
            try:
                while chunk := process.stdout.read(1 << 20):
                    require(out.tell()+len(chunk) <= size, "Download exceeds recorded size")
                    out.write(chunk)
                require(process.wait() == 0, "GitHub download failed")
            finally:
                if process.poll() is None:
                    process.kill()
        require(out.tell() == size, "Downloaded size differs")
        out.seek(0)
        data = out.read(LIMIT + 1)
    require(digest(data) == expected, "Downloaded digest mismatch")
    return data


def numeric(value):
    require(isinstance(value, str) and re.fullmatch("[1-9][0-9]{0,19}", value), "Invalid numeric GitHub ID")
    return int(value)


def source():
    version = re.findall(r'^    version: "([0-9]+\.[0-9]+\.[0-9]+)"$', (ROOT/"blood/package.blood").read_text(), re.M)
    relay = re.findall(r'^const RELAY_VERSION: u64 = ([0-9]+)$', (ROOT/"blood/relay.blood").read_text(), re.M)
    require(len(version) == len(relay) == 1, "Invalid source version or relay")
    sha = subprocess.check_output(["git", "-C", str(ROOT), "rev-parse", "HEAD"], text=True).strip()
    tree = subprocess.check_output(["git", "-C", str(ROOT), "rev-parse", "HEAD^{tree}"], text=True).strip()
    require(valid_sha(sha,40) and valid_sha(tree,40), "Invalid checkout")
    return sha, tree, version[0], int(relay[0])


def names(version, platform):
    extension = "zip" if platform == "macos-arm64" else "tar.gz"
    return [f"{prefix}-{version}-{platform}.{extension}" for prefix in PREFIXES]


def actor(data, owner_id):
    return data.get("login") == OWNER and data.get("id") == owner_id


def workflow_context(sha):
    require(os.environ.get("GITHUB_REPOSITORY") == REPO and os.environ.get("GITHUB_REF") == "refs/heads/main"
            and os.environ.get("GITHUB_WORKFLOW_REF") == f"{REPO}/.github/workflows/local-release.yml@refs/heads/main"
            and os.environ.get("GITHUB_SHA") == sha and os.environ.get("GITHUB_EVENT_NAME") == "workflow_dispatch"
            and os.environ.get("GITHUB_ACTOR") == os.environ.get("GITHUB_TRIGGERING_ACTOR") == OWNER
            and os.environ.get("GITHUB_RUN_ATTEMPT") == "1", "Owner first-attempt main workflow required")
    repo = api("")
    owner = repo["owner"]
    require(repo["full_name"] == REPO and owner["login"] == OWNER and type(owner["id"]) is int, "Wrong repository")
    require(api("git/ref/heads/main")["object"]["sha"] == sha, "Stale main")
    return repo["id"], owner["id"]


def verify_linux_run(run_id, sha, repo_id, owner_id):
    run = api(f"actions/runs/{run_id}")
    workflow = api("actions/workflows/blood.yml")
    require(run["id"] == run_id and run["workflow_id"] == workflow["id"] and run["path"] == ".github/workflows/blood.yml"
            and run["head_sha"] == sha and run["head_branch"] == "main" and run["head_repository"]["id"] == repo_id
            and run["head_repository"]["full_name"] == REPO and run["event"] == "workflow_dispatch"
            and run["status"] == "completed" and run["conclusion"] == "success" and run["run_attempt"] == 1
            and actor(run["actor"], owner_id) and actor(run["triggering_actor"], owner_id), "Linux run not owner-authorized successful exact main first attempt")
    jobs = pages(f"actions/runs/{run_id}/attempts/1/jobs?per_page=100", "jobs")
    check = [j for j in jobs if j["name"].startswith("Build, test and lint on ")]
    require(sorted(j["name"] for j in check) == sorted("Build, test and lint on "+p for p in PLATFORMS), "Not the exact two Linux jobs")
    for j in check:
        require(j["conclusion"] == "success" and j["status"] == "completed" and j["head_sha"] == sha
                and j["run_id"] == run_id and j["run_attempt"] == 1, "Linux platform job failed or differs")
    artifacts = pages(f"actions/runs/{run_id}/artifacts?per_page=100", "artifacts")
    selected = [a for a in artifacts if a["name"].startswith("blood-")]
    require(sorted(a["name"] for a in selected) == sorted("blood-"+p for p in PLATFORMS), "Missing or ambiguous Linux package artifacts")
    result = {}
    for a in selected:
        r = a["workflow_run"]
        require(not a["expired"] and type(a["id"]) is int and r["id"] == run_id and r["head_sha"] == sha
                and r["head_branch"] == "main" and r["repository_id"] == r["head_repository_id"] == repo_id
                and a["digest"].startswith("sha256:"), "Linux artifact provenance mismatch")
        result[a["name"].removeprefix("blood-")] = download(f"actions/artifacts/{a['id']}/zip", a["size_in_bytes"], a["digest"][7:])
    return result


def regular_zip(z, wanted):
    entries = z.infolist()
    require(sorted(i.filename for i in entries) == sorted(wanted), "Unexpected or duplicate ZIP entries")
    out = {}
    total = 0
    for i in entries:
        mode = i.external_attr >> 16
        total += i.file_size
        require(total <= LIMIT and not i.flag_bits & 1 and
                (stat.S_ISDIR(mode) if i.is_dir() else stat.S_ISREG(mode) or (mode & 0o170000)==0),
                "Unsupported ZIP entry or size")
        if not i.is_dir():
            require(i.file_size > 0, "Empty archive member")
            out[i.filename] = z.read(i)
    return out


# Canonical AppleDouble records currently emitted by ditto for the sole
# macOS provenance xattr. Accept no resource fork, Finder flags, additional
# attributes (including quarantine), trailing bytes, or other format.
PROVENANCE_NAME = "com.apple.provenance"
PROVENANCE_SIZE = 11
APPLEDOUBLE_SIZE = 163
APPLEDOUBLE_PREFIX = (
    struct.pack(">II16sH",0x00051607,0x00020000,b"Mac OS X        ",2) +
    struct.pack(">III",9,50,113) + struct.pack(">III",2,APPLEDOUBLE_SIZE,0) +
    bytes(34) +
    struct.pack(">4sIIIIIIIHH",b"ATTR",0,APPLEDOUBLE_SIZE,152,PROVENANCE_SIZE,0,0,0,0,1) +
    struct.pack(">IIHB",152,PROVENANCE_SIZE,0,len(PROVENANCE_NAME)+1) +
    PROVENANCE_NAME.encode()+b"\0"
)


def appledouble_provenance(data):
    require(len(data)==APPLEDOUBLE_SIZE and data.startswith(APPLEDOUBLE_PREFIX),
            "Unsupported AppleDouble metadata: expected sole canonical provenance")
    return data[len(APPLEDOUBLE_PREFIX):]


def sidecar_name(member):
    path=member.rstrip("/")
    parent,leaf=path.rsplit("/",1)
    return f"{parent}/._{leaf}"


def mac_archive(data, prefix, sha, version):
    from io import BytesIO
    app = prefix.replace("-", " ") + ".app/"
    dirs = [app, app+"Contents/", app+"Contents/MacOS/", app+"Contents/Resources/", app+"Contents/_CodeSignature/"]
    files = ["Contents/MacOS/threadlane", "Contents/MacOS/threadlane-phone-relay", "Contents/Resources/Threadlane.icns",
             "Contents/Info.plist", "Contents/_CodeSignature/CodeResources"]
    with zipfile.ZipFile(BytesIO(data)) as z:
        wanted = dirs + [app+x for x in files]
        allowed = {sidecar_name(member) for member in wanted if member!=app}
        extras = [i for i in z.infolist() if i.filename not in wanted]
        require(len({i.filename for i in extras})==len(extras),"Duplicate Mac archive metadata member")
        require(all(i.filename in allowed and i.file_size==APPLEDOUBLE_SIZE for i in extras),
                "Unexpected Mac archive metadata member")
        entries = regular_zip(z,wanted+[i.filename for i in extras])
        for i in extras:
            appledouble_provenance(entries[i.filename])
    info = plistlib.loads(entries[app+"Contents/Info.plist"])
    require(info["CFBundleIdentifier"] == "dev.threadlane.blood" and info["CFBundleExecutable"] == "threadlane"
            and info["CFBundleVersion"] == info["CFBundleShortVersionString"] == version, "Mac bundle identity/version differs")
    binary = entries[app+files[0]]
    for b in [binary, entries[app+files[1]]]:
        require(b[:8] == bytes.fromhex("cffaedfe0c000001"), "Mac binary is not arm64 Mach-O")
    require(sha.encode() in binary, "Mac exact commit stamp missing")
    return tuple(sorted((name[len(app):],digest(content)) for name,content in entries.items()))


def linux_archive(data, prefix, platform, sha):
    from io import BytesIO
    name = prefix.lower()
    wanted = {name, name+".png"}
    entries = {}
    with tarfile.open(fileobj=BytesIO(data), mode="r|gz") as tar:
        for member in tar:
            require(member.name in wanted and member.name not in entries and member.isfile()
                    and 0 < member.size <= LIMIT and sum(map(len, entries.values())) + member.size <= LIMIT,
                    "Unexpected Linux tar member")
            entries[member.name] = tar.extractfile(member).read()
    require(set(entries) == wanted, "Linux tar incomplete")
    binary = entries[name]
    require(binary[:6] == b"\x7fELF\x02\x01" and struct.unpack_from("<H", binary, 18)[0] ==
            (62 if platform == "linux-x86_64" else 183), "Linux architecture differs")
    require(sha.encode() in binary, "Linux exact commit stamp missing")
    require(entries[name+".png"].startswith(b"\x89PNG\r\n\x1a\n"), "Missing Linux icon")
    return (digest(binary),digest(entries[name+".png"]))


def stage(sha, version, owner_id, release_id, expected):
    release = api(f"releases/{release_id}")
    require(release["id"] == release_id and release["draft"] is True and release["prerelease"] is True
            and release["published_at"] is None and release["tag_name"] == "local-mac-stage-"+sha
            and release["target_commitish"] == sha and actor(release["author"], owner_id), "Staging draft owner, tag, source or state differs")
    assets = pages(f"releases/{release_id}/assets?per_page=100")
    require(sorted(a["name"] for a in assets) == sorted(expected) and len({a["id"] for a in assets}) == 3, "Unexpected staged assets")
    result = {}
    for a in assets:
        asset_id, sha256 = expected[a["name"]]
        require(a["id"] == asset_id and a["state"] == "uploaded" and actor(a["uploader"], owner_id)
                and a["digest"] == "sha256:"+sha256, "Staged asset uploader, ID or digest differs")
        result[a["name"]] = download(f"releases/assets/{asset_id}", a["size"], sha256)
    return result


def stage_inputs(args,version):
    expected=dict(zip(names(version,"macos-arm64")+[RECEIPT],
        [(numeric(args.mac_id),args.mac_sha),(numeric(args.blood_mac_id),args.blood_mac_sha),(numeric(args.receipt_id),args.receipt_sha)]))
    require(len({item[0] for item in expected.values()})==3 and
            all(valid_sha(item[1]) for item in expected.values()),"Invalid owner-supplied local asset ID or SHA-256")
    return numeric(args.stage_id),expected


def retrieval_evidence(sha,tree,version,repo_id,owner_id,release_id,expected,files):
    return {"schema":1,"commit":sha,"tree":tree,"version":version,"repository":repo_id,"owner":owner_id,
            "release":release_id,"draft":True,"prerelease":True,"tag":"local-mac-stage-"+sha,"author":owner_id,
            "assets":{name:{"id":expected[name][0],"uploader":owner_id,"sha256":expected[name][1],"size":len(data)}
                                              for name,data in files.items()}}


def retrieve(args):
    # GitHub requires Contents:write to read a draft. This isolated job only
    # retrieves the exact three owner-authorized bytes; no archive or receipt
    # parsing, no release mutations, no signing secrets.
    sha,tree,version,_=source()
    require(args.sha==sha,"Requested source differs")
    repo_id,owner_id=workflow_context(sha)
    release_id,expected=stage_inputs(args,version)
    files=stage(sha,version,owner_id,release_id,expected)
    require(api("git/ref/heads/main")["object"]["sha"]==sha,"Main advanced during draft retrieval")
    out=Path(args.output)
    out.mkdir(mode=0o700)
    for name,data in files.items():
        (out/name).write_bytes(data)
    evidence=retrieval_evidence(sha,tree,version,repo_id,owner_id,release_id,expected,files)
    raw=(json.dumps(evidence,sort_keys=True)+"\n").encode()
    (out/RETRIEVED).write_bytes(raw)
    return digest(raw)


def load_retrieved(args,sha,tree,version,repo_id,owner_id):
    # The verification job has read-only Contents/Actions permissions. Bind
    # the exact same-run artifact to the retrieval job output and to every
    # original owner input independently before parsing the package.
    release_id,expected=stage_inputs(args,version)
    directory=Path(args.stage_directory)
    require(directory.is_dir() and not directory.is_symlink() and
            {p.name for p in directory.iterdir()}==(set(expected)|{RETRIEVED}),"Unexpected retrieved package shape")
    evidence=directory/RETRIEVED
    require(evidence.is_file() and not evidence.is_symlink() and 0<evidence.stat().st_size<16384,"Invalid retrieval evidence file")
    raw=evidence.read_bytes()
    require(valid_sha(args.stage_evidence_sha) and digest(raw)==args.stage_evidence_sha,"Retrieval evidence hash differs")
    files={}
    for name,(_,sha256) in expected.items():
        p=directory/name
        require(p.is_file() and not p.is_symlink() and 0<p.stat().st_size<=LIMIT,"Invalid retrieved asset file")
        data=p.read_bytes()
        require(digest(data)==sha256,"Retrieved asset differs from explicit owner digest")
        files[name]=data
    require(json.loads(raw)==retrieval_evidence(sha,tree,version,repo_id,owner_id,release_id,expected,files),
            "Retrieval evidence does not bind exact source, owner, draft and assets")
    return files


def verify_receipt(raw, sha, tree, version, relay, files):
    require(len(raw) < 16384, "Local receipt too large")
    receipt = json.loads(raw)
    require(receipt == {"schema":1,"provenance":"owner-local-macos-arm64","commit":sha,"tree":tree,"version":version,
                        "blood_archive_sha256":BLOOD_SHA,"worker_build":{"build":sha,"relay":relay,"version":version},
                        "gates":GATES, "archives":{name:{"sha256":digest(data),"size":len(data)} for name,data in files.items()}},
            "Local owner receipt does not bind exact source, gates and archives")


def assemble(args):
    from io import BytesIO
    sha, tree, version, relay = source()
    require(args.sha == sha, "Requested source differs")
    repo_id, owner_id = workflow_context(sha)
    mac_names = names(version,"macos-arm64")
    mac=load_retrieved(args,sha,tree,version,repo_id,owner_id)
    receipt = mac.pop(RECEIPT)
    verify_receipt(receipt,sha,tree,version,relay,mac)
    require(len({mac_archive(mac[name], prefix,sha,version) for prefix,name in zip(PREFIXES,mac_names)}) == 1, "Mac mirror binaries differ")
    files = mac
    for platform, raw in verify_linux_run(numeric(args.linux_run_id),sha,repo_id,owner_id).items():
        wanted = names(version,platform)
        with zipfile.ZipFile(BytesIO(raw)) as z:
            contents = regular_zip(z,wanted)
        require(len({linux_archive(contents[name],prefix,platform,sha) for prefix,name in zip(PREFIXES,wanted)}) == 1, "Linux mirror binaries differ")
        files.update(contents)
    require(api("git/ref/heads/main")["object"]["sha"] == sha,"Main advanced during validation")
    out = Path(args.output)
    out.mkdir(mode=0o700)
    for name,data in files.items():
        (out/name).write_bytes(data)
    manifest = {"commit":sha,"tree":tree,"version":version,"files":{name:digest(data) for name,data in files.items()}}
    (out/VERIFIED).write_text(json.dumps(manifest,sort_keys=True)+"\n")
    return digest((out/VERIFIED).read_bytes())


def recheck(directory, expected):
    sha, tree, version, _ = source()
    workflow_context(sha)
    root = Path(directory)
    raw = (root/VERIFIED).read_bytes()
    require(valid_sha(expected) and digest(raw)==expected,"Verified package evidence changed")
    manifest = json.loads(raw)
    wanted = [name for platform in (*PLATFORMS,"macos-arm64") for name in names(version,platform)]
    require(manifest["commit"]==sha and manifest["tree"]==tree and manifest["version"]==version
            and set(manifest["files"])==set(wanted) and {p.name for p in root.iterdir()}==set(wanted+[VERIFIED]),"Verified package shape differs")
    for name in wanted:
        p=root/name
        require(p.is_file() and not p.is_symlink() and digest(p.read_bytes())==manifest["files"][name],"Verified archive changed")
    (root/VERIFIED).unlink()


def main():
    p=argparse.ArgumentParser(description=__doc__)
    sub=p.add_subparsers(dest="command",required=True)
    a=sub.add_parser("assemble")
    t=sub.add_parser("retrieve")
    for command in (a,t):
        for key in ("sha","stage-id","mac-id","blood-mac-id","receipt-id","mac-sha","blood-mac-sha","receipt-sha","output"):
            command.add_argument("--"+key,required=True)
    for key in ("linux-run-id","stage-directory","stage-evidence-sha"):
        a.add_argument("--"+key,required=True)
    r=sub.add_parser("recheck")
    r.add_argument("--directory",required=True)
    r.add_argument("--expected",required=True)
    args=p.parse_args()
    if args.command=="assemble":
        print(assemble(args))
    elif args.command=="retrieve":
        print(retrieve(args))
    else:
        recheck(args.directory,args.expected)

if __name__=="__main__":
    main()
