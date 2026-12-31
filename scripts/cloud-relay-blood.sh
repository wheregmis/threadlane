#!/usr/bin/env bash
# Actual Worker runtime + native hub and worker; no credentials or model calls.
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
program=${THREADLANE_TEST_PROGRAM:-$repo/blood/threadlane}
client=$repo/relay-client/cli.mjs
nodebin=$(dirname "$(command -v node)")
root=$(mktemp -d)
root=$(cd "$root" && pwd -P)
chmod 700 "$root"
hub=$root/hub; worker=$root/worker; project=$root/project; remote=$root/remote
mkdir -p "$hub" "$worker/tools" "$project" "$remote"
port=$(node -e 'const s=require("net").createServer().listen(0,"127.0.0.1",()=>{console.log(s.address().port);s.close()})')
relay_pid= worker_pid=
cleanup() {
  # Stop only disposable processes with the fixture HOME/board.
  [[ -z $worker_pid ]] || kill "$worker_pid" 2>/dev/null || true
  [[ -z $relay_pid ]] || kill "$relay_pid" 2>/dev/null || true
  touch "$hub/board/stop" 2>/dev/null || true
  sleep 1
  if [[ ${KEEP_THREADLANE_RELAY_FIXTURE:-0} == 1 ]]; then echo "Fixture retained at $root"; else rm -rf "$root"; fi
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
umask 077
printf 'RELAY_BOOTSTRAP_TOKEN=%s\n' "$(openssl rand -hex 32)" > "$root/dev.env"
(cd "$repo/relay" && exec ./node_modules/.bin/wrangler dev --ip 127.0.0.1 --port "$port" --env-file "$root/dev.env" --persist-to "$root/state" --show-interactive-dev-session=false) >"$root/relay.log" 2>&1 & relay_pid=$!
for _ in {1..40}; do if curl -s --max-time 1 "http://127.0.0.1:$port/" >/dev/null; then break; fi; sleep .5; done
curl -s --max-time 3 "http://127.0.0.1:$port/" >/dev/null
# Explicit isolated environment. Worker must find only this fixture's fake Codex.
userpath="$nodebin:/usr/bin:/bin:/usr/sbin:/sbin"
hr() { env -i HOME="$hub" PATH="$userpath" SHELL=/bin/bash THREADLANE_RELAY_HOME="$hub" "$client" "$@"; }
wr() { env -i HOME="$worker" PATH="$worker/tools:$userpath" SHELL=/bin/bash THREADLANE_RELAY_HOME="$worker" THREADLANE_WORKER_PROGRAM="$program" "$client" "$@"; }
tl() { (cd "$project" && env -i HOME="$hub" PATH="$userpath" SHELL=/bin/bash THREADLANE_RELAY_HOME="$hub" THREADLANE_BLOOD_HOME="$hub/board" THREADLANE_CLOUD_CLIENT="$client" "$program" "$@"); }
say() { if ! grep -qF -- "$1" <<<"$out"; then echo "Expected '$1' in: $out" >&2; exit 1; fi; echo "ok: $1"; }
out=$(printf '%064d\n' 0 | hr init "http://127.0.0.1:$port" 2>&1 || true); say 'Relay request rejected (401)'
cut -d= -f2 "$root/dev.env" | hr init "http://127.0.0.1:$port"
hr invite box > "$root/invite"
out=$(node -e 'const fs=require("fs");const raw=fs.readFileSync(process.argv[1],"utf8").trim();const v=JSON.parse(Buffer.from(raw.slice(4),"base64url"));v.invite="0".repeat(64);process.stdout.write("tl1."+Buffer.from(JSON.stringify(v)).toString("base64url"))' "$root/invite" | wr claim 2>&1 || true); say 'Relay request rejected (401)'
wr claim < "$root/invite"
rm "$root/invite"
# Never access the real project's Git history or a signed-in agent.
git init --quiet --initial-branch=main "$project"
git -C "$project" -c user.name=t -c user.email=t@localhost commit --quiet --allow-empty -m start
git clone --quiet "$project" "$remote"
cat > "$worker/tools/codex" <<'FAKE'
#!/bin/sh
if [ "$1" = login ]; then exit 0; fi
echo '{"type":"thread.started","thread_id":"relay-fixture"}'
sleep 2
printf '{"type":"item.completed","item":{"type":"agent_message","text":"I am in %s"}}\n' "$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null || pwd -P)"
FAKE
chmod +x "$worker/tools/codex"
printf 'PATH=%s\n' "$worker/tools:$userpath" > "$worker/.bash_profile"
start_worker() {
  env -i HOME="$worker" PATH="$worker/tools:$userpath" SHELL=/bin/bash THREADLANE_RELAY_HOME="$worker" THREADLANE_WORKER_PROGRAM="$program" "$client" worker box >"$root/worker.log" 2>&1 & worker_pid=$!
}
start_worker
# Moving a name from SSH to the relay must end its SSH link, or that link keeps the machine and the relay never takes over.
printf 'Host box\n  HostName 127.0.0.1\n  Port 1\n' > "$root/ssh.config"
env -i HOME="$hub" PATH="$userpath" SHELL=/bin/bash THREADLANE_RELAY_HOME="$hub" THREADLANE_BLOOD_HOME="$hub/board" THREADLANE_CLOUD_CLIENT="$client" THREADLANE_SSH_CONFIG="$root/ssh.config" THREADLANE_SSH=box "$program" hub start >/dev/null
for _ in {1..40}; do pgrep -f -- '--ssh-link box' >/dev/null && break; sleep .5; done
pgrep -f -- '--ssh-link box' >/dev/null || { echo "The SSH link did not start" >&2; exit 1; }
out=$(tl machines forget box); say 'Removed box'
out=$(tl machines relay box); say 'Relay machine box registered'
for _ in {1..40}; do out=$(tl machines); [[ $out == *'box  Codex'* ]] && break; sleep .5; done
say 'box  Codex'
# A legacy mounted/SSH environment must not override an enrolled relay transport.
env -i HOME="$hub" PATH="$userpath" SHELL=/bin/bash THREADLANE_RELAY_HOME="$hub" THREADLANE_BLOOD_HOME="$hub/board" THREADLANE_CLOUD_CLIENT="$client" THREADLANE_POOL="$root/mounted" THREADLANE_WORKERS=box "$program" machines >/dev/null
schema=$(awk '/^const SCHEMA_VERSION: u64 = / {print $NF}' "$repo/blood/store.blood")
python3 - "$hub/board/threadlane.db" "$schema" <<'PY2'
import sqlite3, sys
with sqlite3.connect(sys.argv[1]) as db:
    assert db.execute("select pool from machines where node='box'").fetchone() == ('',)
    assert db.execute('pragma user_version').fetchone() == (int(sys.argv[2]),)
PY2
out=$(tl machines relay box 2>&1 || true); say 'already registered'
out=$(tl machines update box 2>&1 || true); say 'Update Threadlane on the relay worker locally'
# An unprovisioned project must not fall back to a working directory.
tl add 'Inspect checkout' >/dev/null
tl run T-1 codex --on box >/dev/null
for _ in {1..30}; do out=$(tl show T-1); [[ $out == *'not set up on box'* ]] && break; sleep .5; done
say 'not set up on box'
tl stop T-1 >/dev/null
out=$(tl machines relay-map box); say 'Project label:'
proof=$(tail -1 <<<"$out")
git init --quiet --initial-branch=main "$root/wrong"
git -C "$root/wrong" -c user.name=t -c user.email=t@localhost commit --quiet --allow-empty -m wrong
out=$(printf '%s\n' "$proof" | wr map box "$root/wrong" 2>&1 || true); say 'not the matching repository'
printf '%s\n' "$proof" | wr map box "$remote"
tl team add Engineer codex 'Inspect the fixture' --mode trust >/dev/null
out=$(tl machines role Engineer box); say 'Engineer runs on box'
tl run T-1 Engineer >/dev/null
# Disconnect the transport while the job is underway; reconnect to the same durable ticket.
sleep 1
kill "$worker_pid"; wait "$worker_pid" || true; worker_pid=
start_worker
for _ in {1..100}; do out=$(tl show T-1); [[ $out == *'I am in'* ]] && break; sleep .5; done
say "I am in $remote/.git"
# The same task must be completed, not rerun by reconnecting.
python3 - "$hub/board/threadlane.db" <<'PY'
import sqlite3, sys
with sqlite3.connect(sys.argv[1]) as db:
    assert db.execute("select count(*) from runs where node='box' and output like '%I am in%'").fetchone() == (1,)
PY
out=$(tl machines detach box); say 'Detached this project'
hr revoke box
for _ in {1..40}; do out=$(tl machines); [[ $out == *'Offline'* || $out == *'pairing unavailable'* ]] && break; sleep .5; done
if ! grep -Eq 'Offline|pairing unavailable' <<<"$out"; then echo "$out"; exit 1; fi
out=$(tl machines forget box); say 'Removed box'
echo 'ok: genuine Wrangler relay and native worker round-trip, disconnected session recovery, mapping and revocation'
