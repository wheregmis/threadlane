#!/usr/bin/env bash
# Actual owner CLI and measurement lock recovery on an isolated board.
set -euo pipefail
cd "$(dirname "$0")/../blood"
root=$(mktemp -d)
first=''
trap 'if [[ -n "$first" ]]; then kill "$first" 2>/dev/null || true; fi; rm -rf "$root"' EXIT
export THREADLANE_BLOOD_HOME="$root/board" THREADLANE_SPACES="$root/board"
unset THREADLANE_RELAY_HOME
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
