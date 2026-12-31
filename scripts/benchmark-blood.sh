#!/usr/bin/env bash
# Actual owner CLI and measurement lock recovery on an isolated board.
set -euo pipefail
cd "$(dirname "$0")/../blood"
root=$(mktemp -d)
first=''
slot_owner=''
trap 'if [[ -n "$first" ]]; then kill "$first" 2>/dev/null || true; fi; if [[ -n "$slot_owner" ]]; then kill "$slot_owner" 2>/dev/null || true; fi; rm -rf "$root"' EXIT
trap 'exit 1' HUP INT TERM
export THREADLANE_BLOOD_HOME="$root/board" THREADLANE_SPACES="$root/board"
unset THREADLANE_RELAY_HOME
app="$PWD/threadlane"
export HOME="$root/home"
mkdir -p "$HOME" "$root/project" "$root/bin" "$THREADLANE_BLOOD_HOME/jobs/.job-fixture"
export PATH="$root/bin:$PATH" THREADLANE_FIXTURE_READY="$root/slot-ready"
# Real local jobs now consult the canonical board for durable permission receipts.
# Initialize the disposable board before exercising ordinary worker admission.
(cd "$root/project"; "$app" project >/dev/null)
[[ -f "$THREADLANE_BLOOD_HOME/threadlane.db" ]]
# Launch the actual Threadlane worker entry point with a local fixture CLI.
# Blood lock paths have implementation-specific backing files, so a foreign
# flock fixture could accidentally simulate the wrong lock.
cat > "$root/bin/codex" <<'STUB'
#!/bin/sh
: > "$THREADLANE_FIXTURE_READY"
sleep 4
printf '%s\n' '{"thread_id":"fixture"}' '{"type":"item.completed","item":{"type":"agent_message","text":"fixture done"}}'
STUB
chmod +x "$root/bin/codex"
cat > "$THREADLANE_BLOOD_HOME/jobs/.job-fixture/ticket" <<'TICKET'
{"node":"Local","agent":0,"prompt":"fixture","review":false}
TICKET
(cd "$root/project"; exec "$app" --threadlane-worker "$THREADLANE_BLOOD_HOME/jobs/.job-fixture") &
slot_owner=$!
for _ in {1..400}; do
  [[ -f "$root/slot-ready" ]] && break
  if ! kill -0 "$slot_owner" 2>/dev/null; then
    cat "$THREADLANE_BLOOD_HOME/jobs/.job-fixture/result" >&2 || true
    echo "Fixture worker exited before acquiring its slot" >&2
    exit 1
  fi
  sleep .02
done
[[ -f "$root/slot-ready" ]]
./threadlane benchmark 5 -- /bin/echo drained > "$root/drain" & first=$!
for _ in {1..100}; do
  [[ $(cat "$THREADLANE_BLOOD_HOME/jobs/measurement-state" 2>/dev/null || true) == draining ]] && break
  kill -0 "$first"
  sleep .02
done
[[ $(cat "$THREADLANE_BLOOD_HOME/jobs/measurement-state") == draining ]]
kill -0 "$slot_owner"
wait "$slot_owner"; slot_owner=''
grep '"status":"Done"' "$THREADLANE_BLOOD_HOME/jobs/.job-fixture/result"
wait "$first"; first=''
grep drained "$root/drain"
# The first measurement left its state file behind; stale text is ignored, so wait for
# this process to actually start and hold the lease before testing contention.
rm -f "$THREADLANE_BLOOD_HOME/jobs/measurement-state"
release="$root/release"
measuring="$root/measuring"
./threadlane benchmark 20 -- /bin/sh -c ': > "$1"; echo measured; while [ ! -f "$2" ]; do sleep .05; done' sh "$measuring" "$release" > "$root/first" & first=$!
for _ in {1..400}; do
  [[ -f "$measuring" ]] && break
  kill -0 "$first"
  sleep .02
done
[[ -f "$measuring" ]]
[[ $(cat "$THREADLANE_BLOOD_HOME/jobs/measurement-state") == measuring ]]
set +e
./threadlane benchmark 2 -- /bin/echo overlaps > "$root/second" 2>&1
overlap_status=$?
set -e
if [[ $overlap_status -eq 0 ]]; then echo 'Overlapping lease accepted' >&2; exit 1; fi
if [[ $overlap_status -ne 2 ]]; then echo "Overlapping lease exited $overlap_status, expected 2" >&2; exit 1; fi
grep 'Another measurement has already reserved' "$root/second"
touch "$release"
wait "$first"; first=''
grep 'measured' "$root/first"
grep 'Measurement Done' "$root/first"
# Expired measurement releases the lock, and explicit literal argv is preserved.
if ./threadlane benchmark 1 -- /bin/sleep 3 > "$root/timeout"; then echo 'Timeout unexpectedly succeeded' >&2; exit 1; fi
cat "$root/timeout"
grep -i 'timed out' "$root/timeout"
./threadlane benchmark 2 -- /bin/echo 'literal ; $HOME' | grep -F 'literal ; $HOME'
# Stale state after a process exit is ignored; the OS lock is authoritative.
printf measuring > "$THREADLANE_BLOOD_HOME/jobs/measurement-state"
# The benchmark needs an executable, not Bash's built-in true.
true_path=$(type -P true)
./threadlane benchmark 2 -- "$true_path" | grep 'Done'
