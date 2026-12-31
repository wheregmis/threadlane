#!/usr/bin/env bash
set -euo pipefail
program="$(cd "$(dirname "$0")/../blood" && pwd)/threadlane"
[[ -x "$program" ]] || { echo "Missing built Threadlane" >&2; exit 1; }
root="$(mktemp -d)"
root="$(cd "$root" && pwd -P)"
trap 'rm -rf "$root"' EXIT
trap 'exit 1' HUP INT TERM
home="$root/home"
board="$root/board"
mkdir -p "$home/tools" "$board/jobs" "$root/project"
cat >"$home/tools/codex" <<'FAKE'
#!/bin/sh
# This fixture refuses any inherited API auth and never contacts a real provider.
[ "${OPENAI_API_KEY+x}" != x ] || exit 91
if [ "$1" = login ]; then
    test -r "$CODEX_HOME/auth.json"
    exit $?
fi
profile=${CODEX_HOME##*/}
printf '%s\n' "$profile" >> "$HOME/invocations"
printf '{"type":"thread.started","thread_id":"%s-session"}\n' "$profile"
case "$*" in
    *quota-fixture*) printf '%s\n' '{"type":"turn.failed","error":{"message":"usage limit. resets in 2h"}}'; exit 1 ;;
esac
printf '{"type":"item.completed","item":{"type":"agent_message","text":"used %s"}}\n' "$profile"
FAKE
chmod 700 "$home/tools/codex"
tl() { (cd "$root/project"; env -i HOME="$home" THREADLANE_BLOOD_HOME="$board" PATH="$home/tools:/usr/bin:/bin:/usr/sbin:/sbin" SHELL=/bin/bash OPENAI_API_KEY=fixture-must-not-inherit "$program" "$@"); }
# Local workers consult the board for permission receipts before launching.
tl project >/dev/null
[[ -f "$board/threadlane.db" ]]
tl clis accounts codex add alpha 100
tl clis accounts codex add beta 50
alpha=( "$home"/.threadlane-cli-accounts/*/codex-alpha )
beta=( "$home"/.threadlane-cli-accounts/*/codex-beta )
printf '%s\n' '{"auth_mode":"chatgpt","tokens":{"account_id":"fixture-alpha","login_owner_id":"user-alpha"}}' >"${alpha[0]}/auth.json"
printf '%s\n' '{"auth_mode":"chatgpt","tokens":{"account_id":"fixture-beta","login_owner_id":"user-beta"}}' >"${beta[0]}/auth.json"
tl clis accounts codex check alpha | grep -F available
tl clis accounts codex check beta | grep -F available
job() {
    local name=$1 session=$2 prompt=$3
    dir="$board/jobs/.job-$name"
    mkdir "$dir"
    python3 - "$dir/ticket" "$session" "$prompt" <<'PY'
import json,sys
with open(sys.argv[1],"w") as f: json.dump({"node":"Local","agent":0,"prompt":sys.argv[3],"session":sys.argv[2],"review":False},f)
PY
    tl --threadlane-worker "$dir"
}
expect() {
    python3 - "$dir/result" "$1" "$2" <<'PY'
import json,sys
with open(sys.argv[1]) as f: data=json.load(f)
assert data["status"]==sys.argv[2], data
assert sys.argv[3] in data["output"],data
PY
}
job a '' new; expect Done 'used codex-alpha'
# A profile that changes unexpectedly before a new run is no longer eligible.
printf '%s\n' '{"auth_mode":"chatgpt","tokens":{"account_id":"fixture-other","login_owner_id":"user-other"}}' >"${alpha[0]}/auth.json"
job preflight '' new; expect Done 'used codex-beta'
tl clis accounts codex | grep -F 'sign-in not verified'
printf '%s\n' '{"auth_mode":"chatgpt","tokens":{"account_id":"fixture-alpha","login_owner_id":"user-alpha"}}' >"${alpha[0]}/auth.json"
tl clis accounts codex check alpha | grep -F available
job quota 'codex-alpha-session' quota-fixture; expect 'Account waiting' 'original account'
job b '' new; expect Done 'used codex-beta'
job cooldown codex-alpha-session new; expect 'Account waiting' 'cooling down'
tl clis accounts codex disable alpha
job disabled codex-alpha-session new; expect 'Account unavailable' 'disabled'
tl clis accounts codex enable alpha
printf '%s\n' '{"auth_mode":"chatgpt","tokens":{"account_id":"fixture-other","login_owner_id":"user-other"}}' >"${alpha[0]}/auth.json"
tl clis accounts codex check alpha
job changed codex-alpha-session new; expect 'Account unavailable' 'original account profile changed'
test "$(wc -l <"$home/invocations" | tr -d ' ')" = 4
test "$(grep -c '^codex-alpha$' "$home/invocations")" = 2
test "$(grep -c '^codex-beta$' "$home/invocations")" = 2
echo 'Named accounts: priority, isolated auth, persistent quota and exact session identity passed.'
