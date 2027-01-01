"""Exercise the exact local release entry points with synthetic API metadata and archives."""
import argparse
import copy
import importlib.util
import hashlib
import io
import json
import os
from pathlib import Path
import plistlib
import shutil
import stat
import struct
import tarfile
import tempfile
import unittest
import warnings
from unittest.mock import patch
import zipfile

SPEC=importlib.util.spec_from_file_location("local_release_verify",Path(__file__).with_name("local-release-verify.py"))
V=importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(V)
SHA="a"*40
TREE="b"*40
VERSION="0.3.2"
RELAY=53
OWNER={"login":V.OWNER,"id":17}
REPO_ID=18
RUN=19
STAGE=20


def zip_bytes(files,dirs=()):
    out=io.BytesIO()
    with zipfile.ZipFile(out,"w") as z:
        for name in dirs:
            i=zipfile.ZipInfo(name); i.external_attr=(stat.S_IFDIR|0o755)<<16; z.writestr(i,b"")
        for name,data in files.items():
            z.writestr(name,data)
    return out.getvalue()


def mac(prefix,stamp=SHA,relay_suffix=b''):
    app=prefix.replace("-"," ")+".app/"
    dirs=[app,app+"Contents/",app+"Contents/MacOS/",app+"Contents/Resources/",app+"Contents/_CodeSignature/"]
    binary=bytes.fromhex("cffaedfe0c000001")+stamp.encode()
    return zip_bytes({app+"Contents/MacOS/threadlane":binary,app+"Contents/MacOS/threadlane-phone-relay":binary+relay_suffix,
                      app+"Contents/Resources/Threadlane.icns":b"icon",app+"Contents/_CodeSignature/CodeResources":b"signature",
                      app+"Contents/Info.plist":plistlib.dumps({"CFBundleIdentifier":"dev.threadlane.blood","CFBundleExecutable":"threadlane",
                          "CFBundleVersion":VERSION,"CFBundleShortVersionString":VERSION})},dirs)


def mac_sidecars(prefix,metadata):
    out=io.BytesIO()
    with zipfile.ZipFile(io.BytesIO(mac(prefix))) as original,zipfile.ZipFile(out,"w") as dest:
        for i in original.infolist():
            dest.writestr(i,original.read(i))
        for path,data in metadata:
            dest.writestr(prefix.replace("-"," ")+".app/"+path,data)
    return out.getvalue()


def linux(prefix,platform,stamp=SHA,icon_suffix=b''):
    out=io.BytesIO(); b=bytearray(64);b[:6]=b"\x7fELF\x02\x01";struct.pack_into("<H",b,18,62 if platform=="linux-x86_64" else 183)
    with tarfile.open(fileobj=out,mode="w:gz") as tar:
        for name,data in [(prefix.lower(),bytes(b)+stamp.encode()),(prefix.lower()+".png",b"\x89PNG\r\n\x1a\n"+icon_suffix)]:
            i=tarfile.TarInfo(name);i.size=len(data);tar.addfile(i,io.BytesIO(data))
    return out.getvalue()


class Release(unittest.TestCase):
    def setUp(self):
        self.env={"GITHUB_REPOSITORY":V.REPO,"GITHUB_REF":"refs/heads/main",
                  "GITHUB_WORKFLOW_REF":f"{V.REPO}/.github/workflows/local-release.yml@refs/heads/main",
                  "GITHUB_SHA":SHA,"GITHUB_EVENT_NAME":"workflow_dispatch","GITHUB_ACTOR":V.OWNER,
                  "GITHUB_TRIGGERING_ACTOR":V.OWNER,"GITHUB_RUN_ATTEMPT":"1"}
        self.run={"id":RUN,"workflow_id":21,"path":".github/workflows/blood.yml","head_sha":SHA,"head_branch":"main",
                  "head_repository":{"id":REPO_ID,"full_name":V.REPO},"event":"workflow_dispatch","status":"completed",
                  "conclusion":"success","run_attempt":1,"actor":OWNER.copy(),"triggering_actor":OWNER.copy()}
        self.jobs=[{"name":"Build, test and lint on "+p,"status":"completed","conclusion":"success","head_sha":SHA,"run_id":RUN,"run_attempt":1} for p in V.PLATFORMS]
        self.mac={name:mac(prefix) for name,prefix in zip(V.names(VERSION,"macos-arm64"),V.PREFIXES)}
        self.receipt=json.dumps({"schema":1,"provenance":"owner-local-macos-arm64","commit":SHA,"tree":TREE,"version":VERSION,
                        "blood_archive_sha256":V.BLOOD_SHA,"worker_build":{"build":SHA,"relay":RELAY,"version":VERSION},
                        "gates":V.GATES,"archives":{name:{"sha256":V.digest(data),"size":len(data)} for name,data in self.mac.items()}}).encode()
        self.stage={"id":STAGE,"draft":True,"prerelease":True,"published_at":None,"tag_name":"local-mac-stage-"+SHA,
                    "target_commitish":SHA,"author":OWNER.copy()}
        self.stage_assets=[];self.downloads={}
        for i,(name,data) in enumerate({**self.mac,V.RECEIPT:self.receipt}.items(),100):
            self.stage_assets.append({"id":i,"name":name,"state":"uploaded","uploader":OWNER.copy(),"digest":"sha256:"+V.digest(data),"size":len(data)})
            self.downloads[f"releases/assets/{i}"]=data
        self.artifacts=[]
        for i,platform in enumerate(V.PLATFORMS,200):
            contents={name:linux(prefix,platform) for name,prefix in zip(V.names(VERSION,platform),V.PREFIXES)}
            data=zip_bytes(contents);self.downloads[f"actions/artifacts/{i}/zip"]=data
            self.artifacts.append({"id":i,"name":"blood-"+platform,"expired":False,"digest":"sha256:"+V.digest(data),"size_in_bytes":len(data),
                        "workflow_run":{"id":RUN,"head_sha":SHA,"head_branch":"main","repository_id":REPO_ID,"head_repository_id":REPO_ID}})
        self.main_sha=SHA
        self.tmp=tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.output=Path(self.tmp.name,"package")
        args={"sha":SHA,"linux_run_id":str(RUN),"stage_id":str(STAGE),"output":str(self.output)}
        for prefix,a in zip(("mac","blood_mac","receipt"),self.stage_assets):
            args[prefix+"_id"]=str(a["id"]);args[prefix+"_sha"]=a["digest"][7:]
        self.args=argparse.Namespace(**args)
        for m in [patch.dict(os.environ,self.env,clear=True),patch.object(V,"source",return_value=(SHA,TREE,VERSION,RELAY)),
                  patch.object(V,"api",side_effect=self.api),patch.object(V,"pages",side_effect=self.pages),patch.object(V,"download",side_effect=self.download)]:
            m.start();self.addCleanup(m.stop)
        self.stage_dir=Path(self.tmp.name,"staged")
        self.refresh_stage()

    def refresh_stage(self):
        if self.stage_dir.exists():shutil.rmtree(self.stage_dir)
        retrieve=argparse.Namespace(**vars(self.args));retrieve.output=str(self.stage_dir)
        self.args.stage_evidence_sha=V.retrieve(retrieve)
        self.args.stage_directory=str(self.stage_dir)

    def api(self,path):
        return {"":{"id":REPO_ID,"full_name":V.REPO,"owner":OWNER},"git/ref/heads/main":{"object":{"sha":self.main_sha}},
                f"actions/runs/{RUN}":self.run,"actions/workflows/blood.yml":{"id":21},f"releases/{STAGE}":self.stage}[path]

    def pages(self,path,key=None):
        return {f"actions/runs/{RUN}/attempts/1/jobs?per_page=100":self.jobs,
                f"actions/runs/{RUN}/artifacts?per_page=100":self.artifacts,
                f"releases/{STAGE}/assets?per_page=100":self.stage_assets}[path]

    def download(self,path,size,sha):
        data=self.downloads[path]
        V.require(len(data)==size and V.digest(data)==sha,"Downloaded bytes mismatch")
        return data

    def refuses(self,change,undo,retrieve=False):
        change()
        try:
            with self.assertRaises((ValueError,KeyError,zipfile.BadZipFile,tarfile.TarError)):
                if retrieve:
                    args=argparse.Namespace(**vars(self.args));args.output=str(Path(self.tmp.name,"refused"))
                    V.retrieve(args)
                else:
                    V.assemble(self.args)
            self.assertFalse(self.output.exists())
            self.assertFalse(Path(self.tmp.name,"refused").exists())
        finally:
            undo()

    def test_entrypoint_and_signer_recheck(self):
        # Read-only verification cannot call the draft API after retrieval.
        with patch.object(V,"stage",side_effect=AssertionError("Read-only verifier attempted draft GET")):
            evidence=V.assemble(self.args)
        self.assertEqual(len(list(self.output.iterdir())),7)
        V.recheck(self.output,evidence)
        self.assertEqual(len(list(self.output.iterdir())),6)

    def test_stale_main_or_source(self):
        self.refuses(lambda:setattr(self,"main_sha","c"*40),lambda:setattr(self,"main_sha",SHA))
        self.refuses(lambda:setattr(self.args,"sha","c"*40),lambda:setattr(self.args,"sha",SHA))

    def test_owner_and_rerun_context(self):
        for key,value in [("GITHUB_ACTOR","other"),("GITHUB_TRIGGERING_ACTOR","other"),("GITHUB_RUN_ATTEMPT","2"),
                          ("GITHUB_REF","refs/heads/feature"),("GITHUB_WORKFLOW_REF","wrong"),("GITHUB_SHA","c"*40)]:
            with self.subTest(key=key),patch.dict(os.environ,{key:value}):
                with self.assertRaises(ValueError):V.assemble(self.args)
                args=argparse.Namespace(**vars(self.args));args.output=str(Path(self.tmp.name,"refused"))
                with self.assertRaises(ValueError):V.retrieve(args)
                self.assertFalse(self.output.exists())
                self.assertFalse(Path(self.tmp.name,"refused").exists())

    def test_stage_owner_ids_and_digest(self):
        for key,value in [("draft",False),("prerelease",False),("target_commitish","c"*40),
                          ("tag_name","v0.3.2"),("author",{"id":1,"login":"other"})]:
            before=self.stage[key]
            self.refuses(lambda:self.stage.__setitem__(key,value),lambda:self.stage.__setitem__(key,before),retrieve=True)
        a=self.stage_assets[0]
        for key,value in [("id",333),("uploader",{"id":1,"login":"other"}),("digest","sha256:"+"c"*64),("state","new")]:
            before=a[key]
            self.refuses(lambda:a.__setitem__(key,value),lambda:a.__setitem__(key,before),retrieve=True)
        key="releases/assets/100";before=self.downloads[key]
        self.refuses(lambda:self.downloads.__setitem__(key,b"attacker"),lambda:self.downloads.__setitem__(key,before),retrieve=True)

    def test_linux_run_and_job_provenance(self):
        for key,value in [("head_sha","c"*40),("run_attempt",2),("conclusion","failure"),
                          ("event","pull_request"),("workflow_id",22),("actor",{"login":"other","id":1})]:
            before=self.run[key]
            self.refuses(lambda:self.run.__setitem__(key,value),lambda:self.run.__setitem__(key,before))
        job=self.jobs[0]
        self.refuses(lambda:job.__setitem__("conclusion","cancelled"),lambda:job.__setitem__("conclusion","success"))
        old=self.jobs.pop()
        try:
            with self.assertRaises(ValueError):V.assemble(self.args)
        finally:self.jobs.append(old)
        a=self.artifacts[0]
        self.refuses(lambda:a.__setitem__("expired",True),lambda:a.__setitem__("expired",False))
        before=a["digest"]
        self.refuses(lambda:a.__setitem__("digest","sha256:"+"c"*64),lambda:a.__setitem__("digest",before))
        self.refuses(lambda:self.artifacts.append(copy.deepcopy(a)),lambda:self.artifacts.pop())
        old=self.artifacts.pop()
        try:
            with self.assertRaises(ValueError):V.assemble(self.args)
        finally:self.artifacts.append(old)

    def test_archive_shape_and_stamp(self):
        for prefix in V.PREFIXES:
            with self.assertRaises(ValueError):V.mac_archive(mac(prefix,"c"*40),prefix,SHA,VERSION)
            with self.assertRaises(ValueError):V.linux_archive(linux(prefix,V.PLATFORMS[0],stamp="c"*40),prefix,V.PLATFORMS[0],SHA)
        with self.assertRaises(ValueError):V.mac_archive(zip_bytes({"../outside":b"bad"}),V.PREFIXES[0],SHA,VERSION)
        with self.assertRaises(ValueError):V.linux_archive(linux(V.PREFIXES[0],V.PLATFORMS[1]),V.PREFIXES[0],V.PLATFORMS[0],SHA)

    def test_mirror_relay_and_icon_are_bound(self):
        # Even the explicit owner digest and receipt cannot cover up a mirror
        # whose relay differs while its main executable remains identical.
        names=V.names(VERSION,"macos-arm64")
        changed=mac(V.PREFIXES[1],relay_suffix=b"other relay")
        self.mac[names[1]]=changed
        receipt=json.loads(self.receipt)
        receipt["archives"][names[1]]={"sha256":V.digest(changed),"size":len(changed)}
        raw=json.dumps(receipt).encode()
        for i,data,key in [(1,changed,"blood_mac_sha"),(2,raw,"receipt_sha")]:
            a=self.stage_assets[i];a["digest"]="sha256:"+V.digest(data);a["size"]=len(data)
            self.downloads["releases/assets/"+str(a["id"])]=data
            setattr(self.args,key,V.digest(data))
        self.refresh_stage()
        with self.assertRaisesRegex(ValueError,"Mac mirror"):
            V.assemble(self.args)
        self.assertFalse(self.output.exists())

    def test_appledouble_only_exact_existing_member_and_provenance(self):
        canonical=V.APPLEDOUBLE_PREFIX+b"01234567890"
        self.assertEqual(V.appledouble_provenance(canonical),b"01234567890")
        path="Contents/MacOS/._threadlane"
        maps={V.mac_archive(mac_sidecars(prefix,[(path,canonical)]),prefix,SHA,VERSION) for prefix in V.PREFIXES}
        self.assertEqual(len(maps),1)
        changed=bytearray(canonical);changed[45]=1  # nonempty resource fork descriptor
        cases=[
            [("Contents/._unknown",canonical)],
            [("Contents/../._threadlane",canonical)],
            [(path,canonical+b"trailing")],
            [(path,canonical[:-1])],
            [(path,bytes(changed))],
            [(path,canonical.replace(b"com.apple.provenance",b"com.apple.quarantine"))],
            [(path,canonical[:118]+b"\x00\x02"+canonical[120:])],
            [(path,b"x"*4096)],
            [(path,canonical),(path,canonical)],
        ]
        for metadata in cases:
            with self.subTest(metadata=[(n,len(d)) for n,d in metadata]),warnings.catch_warnings():
                warnings.simplefilter("ignore",UserWarning)
                with self.assertRaises(ValueError):
                    V.mac_archive(mac_sidecars(V.PREFIXES[0],metadata),V.PREFIXES[0],SHA,VERSION)
        # Existing official packages omit sidecars and remain compatible.
        self.assertTrue(V.mac_archive(mac(V.PREFIXES[0]),V.PREFIXES[0],SHA,VERSION))

    def test_appledouble_mirror_payload_mismatch(self):
        names=V.names(VERSION,"macos-arm64")
        for prefix,name in zip(V.PREFIXES,names):
            payload=b"01234567890" if prefix==V.PREFIXES[0] else b"abcdefghijk"
            self.mac[name]=mac_sidecars(prefix,[("Contents/MacOS/._threadlane",V.APPLEDOUBLE_PREFIX+payload)])
        receipt=json.loads(self.receipt)
        receipt["archives"]={name:{"sha256":V.digest(data),"size":len(data)} for name,data in self.mac.items()}
        raw=json.dumps(receipt).encode()
        for i,(data,key) in enumerate([(self.mac[names[0]],"mac_sha"),(self.mac[names[1]],"blood_mac_sha"),(raw,"receipt_sha")]):
            a=self.stage_assets[i];a["digest"]="sha256:"+V.digest(data);a["size"]=len(data)
            self.downloads["releases/assets/"+str(a["id"])]=data
            setattr(self.args,key,V.digest(data))
        self.refresh_stage()
        with self.assertRaisesRegex(ValueError,"Mac mirror"):
            V.assemble(self.args)
        self.assertFalse(self.output.exists())

    def test_linux_mirror_icon_is_bound(self):
        p=V.PLATFORMS[0]
        names=V.names(VERSION,p)
        raw=zip_bytes({names[0]:linux(V.PREFIXES[0],p),names[1]:linux(V.PREFIXES[1],p,icon_suffix=b"other icon")})
        a=self.artifacts[0];a["digest"]="sha256:"+V.digest(raw);a["size_in_bytes"]=len(raw)
        self.downloads["actions/artifacts/"+str(a["id"])+"/zip"]=raw
        with self.assertRaisesRegex(ValueError,"Linux mirror"):
            V.assemble(self.args)
        self.assertFalse(self.output.exists())

    def test_retrieval_transport_owner_hash_and_evidence_bind(self):
        p=self.stage_dir/next(iter(self.mac))
        old=p.read_bytes()
        self.refuses(lambda:p.write_bytes(b"changed"),lambda:p.write_bytes(old))
        evidence=self.stage_dir/V.RETRIEVED
        raw=evidence.read_bytes()
        self.refuses(lambda:evidence.write_bytes(b"changed"),lambda:evidence.write_bytes(raw))
        fake=json.loads(raw);fake["author"]=1
        fake_raw=json.dumps(fake).encode()
        old_sha=self.args.stage_evidence_sha
        self.refuses(lambda:(evidence.write_bytes(fake_raw),setattr(self.args,"stage_evidence_sha",V.digest(fake_raw))),
                     lambda:(evidence.write_bytes(raw),setattr(self.args,"stage_evidence_sha",old_sha)))
        self.refuses(lambda:setattr(self.args,"mac_id","999"),lambda:setattr(self.args,"mac_id",str(self.stage_assets[0]["id"])))
        self.refuses(lambda:setattr(self.args,"mac_sha","c"*64),lambda:setattr(self.args,"mac_sha",self.stage_assets[0]["digest"][7:]))
        extra=self.stage_dir/"extra"
        self.refuses(lambda:extra.write_bytes(b"unexpected"),lambda:extra.unlink())

    def test_retrieval_is_bytes_only_before_read_only_verification(self):
        # A malformed but owner-digest-bound receipt is transported as bytes;
        # only the read-only verifier parses and refuses it.
        raw=b"not json"
        asset=self.stage_assets[2];asset["digest"]="sha256:"+V.digest(raw);asset["size"]=len(raw)
        self.downloads["releases/assets/"+str(asset["id"])]=raw
        self.args.receipt_sha=V.digest(raw)
        self.refresh_stage()
        self.assertEqual((self.stage_dir/V.RECEIPT).read_bytes(),raw)
        with self.assertRaises(ValueError):V.assemble(self.args)
        self.assertFalse(self.output.exists())

    def test_verified_bytes_and_receipt_cannot_change(self):
        with self.assertRaises(ValueError):V.verify_receipt(self.receipt,SHA,"c"*40,VERSION,RELAY,self.mac)
        evidence=V.assemble(self.args)
        archive=self.output/next(iter(self.mac))
        archive.write_bytes(b"changed")
        with self.assertRaises(ValueError):V.recheck(self.output,evidence)
        self.assertTrue((self.output/V.VERIFIED).exists())

class LocalTool(unittest.TestCase):
    def test_pinned_toolchain_cap_is_distinct_from_remote_archive_cap(self):
        spec=importlib.util.spec_from_file_location("prepare",Path(__file__).with_name("prepare-local-mac-release.py"))
        prepare=importlib.util.module_from_spec(spec);spec.loader.exec_module(prepare)
        self.assertEqual(prepare.V.LIMIT,128*1024*1024)
        with tempfile.TemporaryDirectory() as d:
            archive=Path(d,"compiler.tar.gz")
            size=138*1024*1024
            with archive.open("wb") as stream:stream.truncate(size)
            zero=b"\0"*(1024*1024)
            sha=hashlib.sha256()
            for _ in range(138):sha.update(zero)
            with patch.object(prepare.V,"BLOOD_SHA",sha.hexdigest()):
                self.assertEqual(prepare.verify_toolchain_archive(archive),archive.resolve())
                with archive.open("r+b") as stream:stream.write(b"changed")
                with self.assertRaises(ValueError):prepare.verify_toolchain_archive(archive)
            with archive.open("wb") as stream:stream.truncate(prepare.TOOLCHAIN_LIMIT+1)
            with self.assertRaises(ValueError):prepare.verify_toolchain_archive(archive)

    def test_explicit_minisign_only_links_literal_executable(self):
        spec=importlib.util.spec_from_file_location("prepare",Path(__file__).with_name("prepare-local-mac-release.py"))
        prepare=importlib.util.module_from_spec(spec);spec.loader.exec_module(prepare)
        with tempfile.TemporaryDirectory() as d:
            root=Path(d);selected=root/"verified tool";selected.write_text("fixture");selected.chmod(0o700)
            temp=root/"private";temp.mkdir()
            path=prepare.local_minisign(selected,"/usr/bin:/bin",temp)
            self.assertEqual(path,f"{temp/'minisign-command'}:/usr/bin:/bin")
            self.assertEqual((temp/"minisign-command/minisign").resolve(),selected.resolve())
            selected.chmod(0o777)
            with self.assertRaises(ValueError):prepare.local_minisign(selected,"/usr/bin:/bin",temp)

if __name__=="__main__":
    unittest.main()
