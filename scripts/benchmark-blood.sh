#!/usr/bin/env bash
# Actual owner CLI and measurement lock recovery on an isolated board.
set -euo pipefail
cd "$(dirname "$0")/../blood"
root=$(mktemp -d)
first=''
trap 'if [[ -n "$first" ]]; then kill "$first" 2>/dev/null || true; fi; rm -rf "$root"' EXIT
export THREADLANE_BLOOD_HOME="$root/board" THREADLANE_SPACES="$root/board"
unset THREADLANE_RELAY_HOME
mkdir -p "$THREADLANE_BLOOD_HOME/jobs"
# A separate process represents an active worker, not a reentrant lock in one process.
python3 - "$THREADLANE_BLOOD_HOME/jobs/slot-2" "$root/slot-ready" <<'PYLOCK' &
import fcntl, sys, time
from pathlib import Path
with open(sys.argv[1], 'a') as slot:
    fcntl.flock(slot, fcntl.LOCK_EX)
    fcntl.lockf(slot, fcntl.LOCK_EX)
    Path(sys.argv[2]).touch()
    time.sleep(2)
PYLOCK
slot_owner=$!
for _ in {1..100}; do
  [[ -f "$root/slot-ready" ]] && break
  kill -0 "$slot_owner"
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
wait "$slot_owner"
wait "$first"; first=''
grep drained "$root/drain"
./threadlane benchmark 5 -- /bin/sh -c 'sleep 2; echo measured' > "$root/first" & first=$!
for _ in {1..100}; do
  [[ $(cat "$THREADLANE_BLOOD_HOME/jobs/measurement-state" 2>/dev/null || true) == measuring ]] && break
  kill -0 "$first"
  sleep .02
done
[[ $(cat "$THREADLANE_BLOOD_HOME/jobs/measurement-state") == measuring ]]
if ./threadlane benchmark 2 -- /bin/echo overlaps > "$root/second" 2>&1; then echo 'Overlapping lease accepted' >&2; exit 1; fi
grep 'Another measurement has already reserved' "$root/second"
wait "$first"; first=''
grep 'measured' "$root/first"
# Expired measurement releases the lock, and explicit literal argv is preserved.
if ./threadlane benchmark 1 -- /bin/sleep 3 > "$root/timeout"; then echo 'Timeout unexpectedly succeeded' >&2; exit 1; fi
grep -i 'timed out' "$root/timeout"
./threadlane benchmark 2 -- /bin/echo 'literal ; $HOME' | grep -F 'literal ; $HOME'
# Stale state after a process exit is ignored; the OS lock is authoritative.
printf measuring > "$THREADLANE_BLOOD_HOME/jobs/measurement-state"
./threadlane benchmark 2 -- /bin/true | grep 'Done'
