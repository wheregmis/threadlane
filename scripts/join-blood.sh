#!/usr/bin/env bash
# Add this computer to itself as a machine, over a real SSH server with temporary keys. Needs no root. The program and
# the board of both ends live in a temporary home.
set -euo pipefail
cd "$(dirname "$0")/../blood"
program=$PWD/threadlane
# StrictModes checks each parent of the authorized key up to the login home.
root=$(mktemp -d "$HOME/.threadlane-join.XXXXXXXX")
end() {
  if [[ -e $here/board/hub ]]; then threadlane "$root" hub stop >/dev/null; fi
  if [[ -n ${server:-} ]]; then kill "$server" 2>/dev/null || true; fi
  rm -rf "$root"
}
trap end EXIT
trap 'exit 1' HUP INT TERM
here=$root/here there=$root/there
mkdir -p "$here/.ssh" "$here/board" "$there/.local/bin"
ssh-keygen -q -t ed25519 -N '' -f "$root/host"
ssh-keygen -q -t ed25519 -N '' -f "$here/.ssh/id_ed25519"
port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
cat > "$root/sshd" <<EOF
ListenAddress 127.0.0.1
Port $port
HostKey $root/host
PidFile $root/pid
AuthorizedKeysFile $root/allowed
PasswordAuthentication no
KbdInteractiveAuthentication no
UsePAM no
DisableForwarding yes
PermitTTY no
SetEnv HOME=$there SHELL=/bin/bash
# A sign-in starts in the home folder that the system knows.
ForceCommand cd "\$HOME" && export PATH="\$HOME/tools:/usr/bin:/bin:/usr/sbin:/sbin" && exec /bin/sh -c "\$SSH_ORIGINAL_COMMAND"
EOF
/usr/sbin/sshd -D -e -f "$root/sshd" 2>"$root/log" &
server=$!
for _ in {1..50}; do [[ -s $root/pid ]] && break; kill -0 "$server"; sleep .1; done

# SSH itself takes the home folder from the system and not from HOME, so its settings name every file.
cat > "$here/config" <<EOF
IdentityFile $here/.ssh/id_ed25519
IdentitiesOnly yes
UserKnownHostsFile $here/.ssh/known_hosts
GlobalKnownHostsFile /dev/null
EOF
git init --quiet --initial-branch=main "$root/My app"
git -C "$root/My app" -c user.name=t -c user.email=t@localhost commit --quiet --allow-empty -m start
mkdir "$root/plain"

echo 'PATH=/usr/bin:/bin:/usr/sbin:/sbin' > "$here/.bash_profile"
threadlane_status() { (cd "$1" && shift && env -i PATH=/usr/bin:/bin:/usr/sbin:/sbin SHELL=/bin/bash HOME="$here" THREADLANE_BLOOD_HOME="$here/board" THREADLANE_SSH_CONFIG="$here/config" "$program" "$@" 2>&1); }
threadlane() { threadlane_status "$@" || true; }
says() { if ! grep -qF -- "$1" <<<"$out"; then echo "Expected '$1' in: $out" >&2; exit 1; fi; echo "ok: $1"; }
endpoint="$(id -un)@127.0.0.1:$port"
label='Office Linux'
cp "$here/config" "$root/before-config"
connect() { out=$(threadlane "$root/plain" machines connect "$endpoint" "$label" "$@"); }
add() { out=$(threadlane "$1" machines add "$label" "${@:2}"); }

# Enroll without any projects. An unknown key requires exactly the same explicit trust.
connect; says "has not connected to $label ($endpoint) before"
key=$(grep -o 'SHA256:[^ ]*' <<<"$out" | head -1 | sed 's/\.$//')
[[ $key == "$(ssh-keygen -lf "$root/host.pub" | cut -d' ' -f2)" ]]
[[ ! -e $here/.ssh/known_hosts ]]
connect --trust SHA256:other; says "could not be saved"
connect --trust "$key"; says "ssh-copy-id -p $port $(id -un)@127.0.0.1"
cmp "$here/config" "$root/before-config"

cp "$here/.ssh/id_ed25519.pub" "$root/allowed"
# Keep an old build fixture for a later update. Initially the worker is absent: enrollment must install it.
cat > "$root/old-worker" <<'OLD'
#!/bin/sh
case "$1" in
  --version) printf '0.2.2\n';;
  --worker-build) printf '{"version":"0.2.2","relay":20,"build":""}\n';;
  --station) printf 'tl:card={"relay":20}\n';;
  *) exit 2;;
esac
OLD
chmod +x "$root/old-worker"
# An agent that only says where it works. It is found through the login shell there, and is not signed in at first.
mkdir "$there/tools"
cat > "$there/tools/codex" <<'EOF'
#!/bin/sh
if [ "$1" = login ]; then [ -e "$HOME/signed" ]; exit; fi
# A non-Git mapped folder must never receive a writable provider mode.
if [ "$(pwd -P)" = "$HOME/plain" ]; then
  case " $* " in *" --sandbox read-only "*) ;; *) echo 'Unsafe writable mapped folder' >&2; exit 1;; esac
fi
echo '{"type":"thread.started","thread_id":"s-1"}'
printf '{"type":"item.completed","item":{"type":"agent_message","text":"I am in %s"}}\n' "$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null || pwd -P)"
EOF
chmod +x "$there/tools/codex"
echo "echo Welcome; PATH=$there/tools:/usr/bin:/bin:/usr/sbin:/sbin" > "$there/.bash_profile"
# Never reach a real provider CLI in this fixture, even if the runner has one installed.
resolved=$(ssh -F "$here/config" -T -o BatchMode=yes -o StrictHostKeyChecking=yes -o ForwardAgent=no -p "$port" -- "$(id -un)@127.0.0.1" 'bash -lic "command -v codex"' | tail -1)
[[ $resolved == "$there/tools/codex" ]]
connect; says "$label is ready"; says "codex login"
python3 - "$there" "$here" <<'PY2'
import json, pathlib, sqlite3, sys, stat
there, here = map(pathlib.Path, sys.argv[1:]); cfg = json.loads((there/".threadlane-worker.json").read_text())
assert cfg["node"].startswith("worker-") and cfg["workspace"]=="" and not cfg.get("projects"),cfg
assert stat.S_IMODE((there/".threadlane-worker.json").stat().st_mode)==0o600
with sqlite3.connect(here/"board/threadlane.db") as db:
    assert db.execute("select count(*) from projects").fetchone()==(0,)
    assert db.execute("select value from options where name=?",("managed:"+cfg["node"],)).fetchone()==('1',)
PY2
node=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["node"])' "$there/.threadlane-worker.json")
cmp "$program" "$there/.local/bin/threadlane-blood"
for _ in {1..40}; do
  out=$(threadlane "$root/plain" machines)
  [[ $out == *"$label  Codex"* ]] && break
  sleep .5
done
says "$label  Codex"
# A new endpoint cannot steal an existing display name; the original endpoint stays unchanged.
out=$(threadlane "$root/plain" machines connect "$(id -un)@127.0.0.1:$(($port==65535 ? $port-1 : $port+1))" "$label")
says "different worker already uses that name"
cmp "$here/config" "$root/before-config"
touch "$there/signed"
threadlane "$root/My app" add "Try it" >/dev/null
threadlane "$root/My app" run T-1 codex --on "$label" >/dev/null
for _ in {1..30}; do out=$(threadlane "$root/My app" show T-1); [[ $out == *"not set up on"* ]] && break; sleep .5; done
says "not set up on"
! grep -q "I am in" <<<"$out"
threadlane "$root/My app" stop T-1 >/dev/null
# Attach the project through the original alias; no new alias or account is created.
add "$root/My app"; says "$label is ready"
[[ $(git -C "$there/threadlane/My-app" log --format=%s) == start ]]
cmp "$here/config" "$root/before-config"
# A folder belonging to a different Git history cannot replace a project's checkout.
git init --quiet --initial-branch=main "$there/wrong"
git -C "$there/wrong" -c user.name=t -c user.email=t@localhost commit --quiet --allow-empty -m unrelated
add "$root/My app" --folder "$there/wrong"; says "not the matching project"

# Again finds the same folder, and a second project gets its own.
add "$root/My app"; says "$label is ready"
git clone --quiet "$root/My app" "$root/second"
git -C "$root/second" remote remove origin
threadlane "$root/second" add "Another" >/dev/null
add "$root/second"; says "$label is ready"
[[ $(ls "$there/threadlane") == $'My-app\nsecond' ]]
python3 - "$there" <<'EOF'
import json, sys
c = json.load(open(sys.argv[1] + "/.threadlane-worker.json"))
assert c["node"].startswith("worker-") and [p["dir"].rsplit("/", 1)[1] for p in c["projects"]] == ["My-app", "second"], c
EOF
threadlane "$root/plain" add "No repository" >/dev/null
add "$root/plain"; says "is not a Git repository"
mkdir "$there/plain"
add "$root/plain" --folder "$there/plain"; says "$label is ready"; says "cannot edit or delegate work"
# A team placement applies only in the selected project.
threadlane "$root/My app" team add Engineer codex "Inspect the fixture" --mode trust >/dev/null
out=$(threadlane "$root/My app" machines role Engineer "$label"); says "Engineer runs on $label"
python3 - "$here" <<'PY2'
import sqlite3, sys
with sqlite3.connect(sys.argv[1]+"/board/threadlane.db") as db:
    node = db.execute("select node from machines").fetchone()[0]
    assert db.execute("select name,value from options where name like 'role-machine:%'").fetchall()==[('role-machine:1:engineer',node)]
PY2
# Rename in the app without changing the SSH endpoint, stable station, or role pin.
old_label=$label; label='Office Linux - renamed'
out=$(threadlane "$root/My app" machines rename "$old_label" "$label"); says "Renamed to $label"
python3 - "$here" "$there" "$endpoint" "$label" <<'PY2'
import sqlite3,json,sys
cfg=json.load(open(sys.argv[2]+"/.threadlane-worker.json")); node=cfg['node']
with sqlite3.connect(sys.argv[1]+"/board/threadlane.db") as db:
 assert db.execute("select node from machines").fetchone()==(node,)
 assert db.execute("select value from options where name=?",('ssh-endpoint:'+node,)).fetchone()==(sys.argv[3],)
 assert db.execute("select value from options where name=?",('machine-name:'+node,)).fetchone()==(sys.argv[4],)
 assert db.execute("select value from options where name='role-machine:1:engineer'").fetchone()==(node,)
 assert db.execute("select count(*) from options where name like ?",('place:'+node+':%',)).fetchone()==(3,)
PY2
cmp "$here/config" "$root/before-config"
# Each project's work runs in its own folder there.
threadlane "$root/second" run T-2 codex --on "$label" >/dev/null
threadlane "$root/My app" run T-1 Engineer >/dev/null
for _ in {1..60}; do
  out=$(threadlane "$root/second" show T-2; threadlane "$root/My app" show T-1)
  [[ $(grep -c 'I am in' <<<"$out") == 2 ]] && break
  sleep .5
done
says "I am in $there/threadlane/second/.git"
says "I am in $there/threadlane/My-app/.git"
# The live authenticated SSH transport runs cleanup only after the hub and the
# worker independently prove an old archived copy is safe. The fake agent's
# session is initially resumable, so it must be retained.
threadlane "$root/My app" wait T-1 >/dev/null
threadlane "$root/My app" archive T-1 >/dev/null
out=$(threadlane "$root/My app" machines cleanup "$label"); says "Agent session can be resumed"
threadlane "$root/My app" hub stop >/dev/null
# The disposable fixture simulates a retired, non-resumable task and ages its
# existing worktree. Use a local bare origin whose branch already includes it.
git init --bare --quiet --initial-branch=main "$root/cleanup-origin"
git -C "$root/My app" push --quiet "$root/cleanup-origin" main
old_origin=$(git -C "$there/threadlane/My-app" remote get-url origin 2>/dev/null || true)
if [[ -n $old_origin ]]; then
  git -C "$there/threadlane/My-app" remote set-url origin "$root/cleanup-origin"
else
  git -C "$there/threadlane/My-app" remote add origin "$root/cleanup-origin"
fi
tree=$(python3 - "$here" "$there" "$node" <<'PY2'
import os, pathlib, sqlite3, sys, time
here, there, node = sys.argv[1:]
before = int(time.time()) - 8*86400
with sqlite3.connect(pathlib.Path(here)/"board/threadlane.db") as db:
    task, = db.execute("SELECT id FROM tasks WHERE title='Try it'").fetchone()
    assert db.execute("SELECT gone FROM tasks WHERE id=?", (task,)).fetchone() == (1,)
    tree, = db.execute("SELECT tree FROM runs WHERE task=? AND node=? AND session!='' AND live=0 ORDER BY id DESC LIMIT 1", (task,node)).fetchone()
    assert tree.startswith("T-")
    db.execute("UPDATE runs SET session='', at=? WHERE task=?", (before,task))
    db.execute("UPDATE steps SET at=? WHERE run IN (SELECT id FROM runs WHERE task=?)", (before,task))
path = pathlib.Path(there)/".threadlane-worktrees"/tree
assert path.is_dir()
os.utime(path, (before,before))
print(tree)
PY2
)
threadlane "$root/My app" hub start >/dev/null
for _ in {1..60}; do out=$(threadlane "$root/My app" machines); [[ $out == *"$label  Codex"* ]] && break; sleep .5; done
for _ in {1..60}; do
  out=$(threadlane "$root/My app" machines cleanup "$label")
  [[ $out != *"Another cleanup"* && $out != *"must be online"* ]] && break
  sleep .5
done
says "Eligible: clean and merged"
[[ -d "$there/.threadlane-worktrees/$tree" ]]
out=$(threadlane "$root/My app" machines cleanup "$label" --apply); says "Removed checkout; branch retained."
[[ ! -e "$there/.threadlane-worktrees/$tree" ]]
git -C "$there/threadlane/My-app" rev-parse --verify "refs/heads/threadlane-blood/$tree" >/dev/null
if [[ -n $old_origin ]]; then
  git -C "$there/threadlane/My-app" remote set-url origin "$old_origin"
else
  git -C "$there/threadlane/My-app" remote remove origin
fi
threadlane "$root/My app" restore T-1 >/dev/null
# Simulate an installed old development worker after successful work. Use the same
# version string, different protocol. The hub must not replace while work is unresolved.
cp "$there/.threadlane-worker.json" "$root/station-before-update"
cp "$root/old-worker" "$there/.local/bin/stale-new"
mv "$there/.local/bin/stale-new" "$there/.local/bin/threadlane-blood"
mkdir -p "$there/.threadlane-jobs/.job-test-updating"
touch "$there/.threadlane-jobs/.job-test-updating/ticket"
if out=$(threadlane_status "$root/My app" machines update "$label"); then
    echo "Busy worker update unexpectedly succeeded" >&2
    exit 1
fi
says "unfinished work"
cmp "$root/old-worker" "$there/.local/bin/threadlane-blood"
cmp "$root/station-before-update" "$there/.threadlane-worker.json"
rm -rf "$there/.threadlane-jobs/.job-test-updating"
out=$(threadlane_status "$root/My app" machines update "$label"); says "Verified installation"
cmp "$program" "$there/.local/bin/threadlane-blood"
cmp "$root/station-before-update" "$there/.threadlane-worker.json"
for _ in {1..60}; do
  out=$(threadlane "$root/My app" machines)
  [[ $out == *"$label  Codex"* ]] && break
  sleep .5
done
says "$label  Codex"
out=$(threadlane "$root/My app" show T-1); says "I am in $there/threadlane/My-app/.git"
# A project that was not set up there does not start in another one's folder.
git clone --quiet "$root/My app" "$root/third"
threadlane "$root/third" add "Elsewhere" >/dev/null
threadlane "$root/third" run T-4 codex --on "$label" >/dev/null
for _ in {1..60}; do
  out=$(threadlane "$root/third" show T-4)
  [[ $out == *"third is not set up on"* ]] && break
  sleep .5
done
says "third is not set up on"
# Explicit non-Git mapping runs read-only in the chosen path, not in another repo.
threadlane "$root/plain" run T-3 codex --on "$label" >/dev/null
for _ in {1..60}; do out=$(threadlane "$root/plain" show T-3); [[ $out == *"I am in"* ]] && break; sleep .5; done
says "I am in $there/plain"
says "Not a Git checkout"
# Detaching every project preserves the worker; no silent legacy-workspace fallback.
for dir in "$root/My app" "$root/second" "$root/plain"; do
   out=$(threadlane "$dir" machines detach "$label"); says "Detached this project"
done
python3 - "$here" "$there" <<'PY2'
import sqlite3, json, sys
with sqlite3.connect(sys.argv[1]+"/board/threadlane.db") as db:
    node = db.execute("select node from machines").fetchone()[0]
    assert db.execute("select count(*) from options where name like ?",("place:"+node+":%",)).fetchone()==(0,)
    assert db.execute("select value from options where name=?",("managed:"+node,)).fetchone()==('1',)
    assert db.execute("select count(*) from machines where node=?",(node,)).fetchone()==(1,)
assert len(json.load(open(sys.argv[2]+"/.threadlane-worker.json"))["projects"])==3
PY2
out=$(threadlane "$root/My app" add "Unmapped after detach"); detached=$(tail -1 <<<"$out")
[[ $detached =~ ^T-[0-9]+$ ]]
threadlane "$root/My app" run "$detached" Engineer >/dev/null
for _ in {1..30}; do out=$(threadlane "$root/My app" show "$detached"); [[ $out == *"not set up on"* ]] && break; sleep .5; done
says "not set up on"
! grep -q "I am in" <<<"$out"
threadlane "$root/My app" stop "$detached" >/dev/null
# Reusing the same alias and project finds its original folder, without copying twice.
add "$root/My app"; says "$label is ready"
[[ $(ls "$there/threadlane") == $'My-app\nsecond' ]]
# Another computer's worker is not taken over.
python3 - "$there" <<'PY2'
from pathlib import Path
import json,sys
p=Path(sys.argv[1])/".threadlane-worker.json"; cfg=json.loads(p.read_text());cfg['node']='mini';p.write_text(json.dumps(cfg))
PY2
add "$root/second"; says "already set up under the ID mini"
