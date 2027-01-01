#!/usr/bin/env python3
"""Owner-local validation and package preparation; never uploads or signs release manifests."""
import argparse
import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import platform
import shutil
import stat
import subprocess
import tempfile
import zipfile

SPEC = importlib.util.spec_from_file_location("verify", Path(__file__).with_name("local-release-verify.py"))
V = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(V)


def verify_local_archive(path,prefix,sha,version,temp,env):
    # Locally created owner archive only. Validate all exact member names and
    # types first; then use the Mac system unpacker and native deep signature.
    data=path.read_bytes()
    normalized=V.mac_archive(data,prefix,sha,version)
    expected=dict(normalized)
    # ditto restores canonical AppleDouble records as actual xattrs, not
    # visible files. Bind their exact payload to the corresponding member.
    provenance={}
    app_prefix=prefix.replace("-"," ")+".app/"
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        for rel in list(expected):
            sidecar=Path(rel)
            if sidecar.name.startswith("._"):
                real=str(sidecar.parent/sidecar.name[2:])
                provenance[real]=V.appledouble_provenance(z.read(app_prefix+rel))
                del expected[rel]
    dest=temp/prefix
    dest.mkdir(mode=0o700)
    subprocess.run(["/usr/bin/ditto","-x","-k",str(path),str(dest)],check=True,env=env)
    app=dest/(prefix.replace("-"," ")+".app")
    V.require(app.is_dir() and not app.is_symlink(),"Unexpected extracted app")
    files={}
    observed=set()
    host_provenance=set()
    for item in [app,*app.rglob("*")]:
        V.require(not item.is_symlink() and (item.is_dir() or item.is_file()),"Unsupported extracted entry")
        relative=str(item.relative_to(app))
        if item.is_file():
            files[relative]=V.digest(item.read_bytes())
        attrs=subprocess.check_output(["/usr/bin/xattr",str(item)],env=env,text=True).splitlines()
        if relative in provenance:
            V.require(attrs==[V.PROVENANCE_NAME],"Extracted provenance xattr missing or extra attributes present")
            payload=bytes.fromhex(subprocess.check_output(["/usr/bin/xattr","-px",V.PROVENANCE_NAME,str(item)],env=env,text=True))
            V.require(payload==provenance[relative],"Extracted provenance payload differs")
            observed.add(relative)
        elif attrs==[V.PROVENANCE_NAME]:
            # macOS can assign its own provenance on extraction, even to every
            # member of an old archive with no sidecars. It is not archive
            # evidence; accept only the consistent canonical-size single
            # host-added attribute, never other metadata or extra members.
            payload=bytes.fromhex(subprocess.check_output(["/usr/bin/xattr","-px",V.PROVENANCE_NAME,str(item)],env=env,text=True))
            V.require(len(payload)==V.PROVENANCE_SIZE,"Unexpected host provenance size")
            host_provenance.add(payload)
            V.require(len(host_provenance)==1,"Inconsistent host-added provenance")
        else:
            V.require(not attrs,"Unexpected extracted extended attributes")
    V.require(files==expected and observed==set(provenance),"Native extracted bundle differs from archive")
    subprocess.run(["/usr/bin/codesign","--verify","--deep","--strict",str(app)],check=True,env=env)
    # Mirror equality includes exact raw AppleDouble metadata.
    V.require(path.read_bytes()==data,"Local archive changed during native validation")
    return normalized


def local_minisign(selected, path, temporary):
    # The owner may explicitly select an already verified local executable.
    # Add only that literal command, never the selected directory, to PATH.
    found=selected or shutil.which("minisign",path=path)
    V.require(found is not None,"Install minisign or select an already verified local executable with --minisign")
    tool=Path(found).resolve(strict=True)
    meta=tool.stat()
    V.require(stat.S_ISREG(meta.st_mode) and os.access(tool,os.X_OK) and
              meta.st_uid in (0,os.getuid()) and not meta.st_mode & 0o022,
              "minisign must resolve to an owner-trusted regular executable")
    shim=temporary/"minisign-command"
    shim.mkdir(mode=0o700)
    (shim/"minisign").symlink_to(tool)
    return f"{shim}:{path}"


# This is the trusted, independently pinned compiler distribution, not a
# remotely staged package; keep the remote archive verification cap unchanged.
TOOLCHAIN_LIMIT=256*1024*1024


def verify_toolchain_archive(path):
    archive=Path(path).resolve(strict=True)
    V.require(archive.is_file() and 0<archive.stat().st_size<=TOOLCHAIN_LIMIT,"Invalid official Blood archive size")
    with archive.open("rb") as stream:
        digest=hashlib.sha256()
        remaining=TOOLCHAIN_LIMIT
        while chunk:=stream.read(1024*1024):
            remaining-=len(chunk)
            V.require(remaining>=0,"Official Blood archive exceeds size limit")
            digest.update(chunk)
    V.require(digest.hexdigest()==V.BLOOD_SHA,"Wrong official Blood archive digest")
    return archive


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--blood-archive",type=Path,required=True,help="Official pinned macOS Blood 0.0.28 tar.gz")
    p.add_argument("--output",type=Path,required=True,help="New private directory for logs and successful staged files")
    p.add_argument("--minisign",type=Path,help="Explicit already verified local minisign executable (no install or PATH change)")
    args=p.parse_args()
    V.require(platform.system()=="Darwin" and platform.machine()=="arm64","Apple silicon Mac required")
    sha,tree,version,relay=V.source()
    git=lambda *a: subprocess.check_output(["git","-C",str(V.ROOT),*a],text=True).strip()
    V.require(not git("status","--porcelain","--untracked-files=all"),"Clean disposable checkout required")
    V.require(git("remote","get-url","origin")=="https://github.com/wheregmis/threadlane.git","Canonical source remote required")
    V.require(V.api("git/ref/heads/main")["object"]["sha"]==sha,"Exact current main required")
    V.require(json.loads(subprocess.check_output(["gh","api","user"]))["login"]==V.OWNER,"Owner GitHub account required")
    archive=verify_toolchain_archive(args.blood_archive)
    out=args.output.absolute()
    V.require(not out.is_relative_to(V.ROOT),"Output must be outside source checkout")
    out.mkdir(mode=0o700)
    logs=out/"logs"
    logs.mkdir(mode=0o700)
    cache_parent=Path.home()/"Library/Caches"
    V.require(cache_parent.is_dir() and cache_parent.resolve()==cache_parent and cache_parent.stat().st_uid==os.getuid(),"Owner non-temp HOME parent required")
    with tempfile.TemporaryDirectory(prefix="threadlane-local-release.",dir=cache_parent) as private_home, tempfile.TemporaryDirectory(prefix="tl.",dir="/private/tmp") as private_tmp:
        home=Path(private_home); tmp=Path(private_tmp)
        tool=tmp/"tool"; tool.mkdir()
        # Only the official archive whose full SHA-256 was pinned above.
        subprocess.run(["/usr/bin/tar","-xzf",str(archive),"-C",str(tool)],check=True)
        binaries=[x for x in tool.rglob("blood") if x.is_file() and os.access(x,os.X_OK)]
        V.require(len(binaries)==1,"Unexpected official toolchain archive shape")
        blood=binaries[0]
        # No provider credentials, GitHub token or release signer in any local test/build environment.
        path=local_minisign(args.minisign,f"{blood.parent}:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin",tmp)
        env={"PATH":path,"HOME":str(home),"TMPDIR":str(tmp)+"/","LANG":"C","LC_ALL":"C","BLOOD_TOOLCHAIN":"local",
             "BLOOD_CC":"/usr/bin/clang","BLOOD_NO_VERDICT_CACHE":"1","BLOOD_JOBS":"2",
             "BLOOD_CACHE_DIR":str(home/"blood-cache"),"THREADLANE_BLOOD_HOME":str(home/"state"),
             "THREADLANE_SPACES":str(home/"spaces"),"THREADLANE_RELAY_HOME":str(home/"relay"),"GITHUB_SHA":sha}
        for d in (home/"state",home/"spaces",home/"relay",home/".threadlane-worktrees",home/"state/.threadlane-worktrees"):
            d.mkdir(mode=0o700)
        V.require(subprocess.check_output([str(blood),"--version"],env=env,text=True).startswith("blood 0.0.28 "), "Wrong compiler version")
        package=tmp/"package"
        gates=[
            ("pkg-fetch",["blood","pkg","fetch"]),
            ("build-stamp",["scripts/check-build-stamp.sh"]),
            ("provision",["python3","-B","scripts/test_provision_verifier_linux.py"]),
            ("cache",["python3","-B","scripts/test-blood-cache.py"]),
            ("publish",["python3","-B","scripts/test_publish_blood.py"]),
            ("ios-scroll",["scripts/test-ios-scroll-velocity.sh"]),
            ("macos-identity",["scripts/test-macos-update-identity.sh"]),
            ("installer-probe",["scripts/test-install-existing-cli.sh"]),
            ("local-release-tests",["python3","-B","scripts/test_local_release.py"]),
            ("check",["blood","check"]),
            ("lint",["blood","lint"]),
            ("native-test",["blood","test"]),
            ("bundle",["scripts/bundle-blood.sh"]),
            ("pack",["scripts/pack-blood.sh","blood/Threadlane.app",str(package)]),
            ("installer",["scripts/install-blood.sh",str(package)]),
            ("cli",["/bin/sh","-ec",'blood/threadlane add "Check the build"; blood/threadlane tasks | grep "Check the build"']),
            ("benchmark",["bash","scripts/benchmark-blood.sh"]),
            ("accounts",["bash","scripts/accounts-blood.sh"]),
            ("worker-artifact",["scripts/worker-artifact.sh",str(tmp/"worker-artifact")]),
        ]
        V.require([name for name,_ in gates]==V.GATES,"Local test gates differ")
        cli_started=False
        try:
            for name,command in gates:
                if name=="cli":cli_started=True
                print(f"Running {name}",flush=True)
                with (logs/f"{name}.log").open("wb") as log:
                    subprocess.run(command,cwd=V.ROOT,env=env,stdout=log,stderr=subprocess.STDOUT,check=True)
                V.require(not git("status","--porcelain","--untracked-files=all"),f"Source changed during {name}")
        finally:
            # Any CLI fixture hub is confined to this synthetic board. The
            # installer fixture independently stops its own isolated hub.
            program=V.ROOT/"blood/threadlane"
            if cli_started and program.is_file() and os.access(program,os.X_OK):
                subprocess.run([str(program),"hub","stop"],cwd=V.ROOT,env=env,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=10)
        app=V.ROOT/"blood/Threadlane.app"
        subprocess.run(["/usr/bin/codesign","--verify","--deep","--strict",str(app)],check=True,env=env)
        worker=json.loads(subprocess.check_output([str(app/"Contents/MacOS/threadlane"),"--worker-build"],env=env))
        V.require(worker=={"build":sha,"relay":relay,"version":version},"Local worker stamp differs")
        names=V.names(version,"macos-arm64")
        V.require({p.name for p in package.iterdir()}==set(names),"Unexpected local Mac archive")
        files={name:(package/name).read_bytes() for name in names}
        V.require(len({verify_local_archive(package/name,prefix,sha,version,tmp,env) for prefix,name in zip(V.PREFIXES,names)})==1,"Local mirror differs")
        V.require(V.api("git/ref/heads/main")["object"]["sha"]==sha,"Main advanced during local build")
        receipt={"schema":1,"provenance":"owner-local-macos-arm64","commit":sha,"tree":tree,"version":version,
                 "blood_archive_sha256":V.BLOOD_SHA,"worker_build":worker,"gates":V.GATES,
                 "archives":{name:{"sha256":V.digest(data),"size":len(data)} for name,data in files.items()}}
        raw=(json.dumps(receipt,sort_keys=True)+"\n").encode()
        V.verify_receipt(raw,sha,tree,version,relay,files)
        for name,data in files.items():
            (out/name).write_bytes(data)
        # Receipt last: a failed gate never produces stageable evidence.
        (out/V.RECEIPT).write_bytes(raw)
        print(f"Exact owner-local package ready for explicit draft staging: {out}")
        for name,data in {**files,V.RECEIPT:raw}.items():
            print(f"{name}: {V.digest(data)}")
        print("No release, upload, signing-key access or installation occurred.")

if __name__=="__main__":
    main()
